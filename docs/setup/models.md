# Models & Gallery

HoodTuber ships with **six ready-to-use characters**. All models are plain folders under `character/` (copied into your local library on startup) and can be switched live with one click.

## Overview of Shipped Models

| Model | Type | Ambient Lighting | Keyboard Reactive | Highlights |
| --- | --- | --- | --- | --- |
| **Hoodie v2** | Shader / Single-image | Yes | Yes | Laptop typing, glasses, rim light from OBS scene |
| **Mina** | Layered | Yes | Yes | Multi-layer character, long dark hair, jacket & shorts |
| **Panda** | Shader / Single-image | No | No | Paw & ear animation, dance toggle, wave |
| **Red Duck** | Atlas / Sprite | No | Yes | Wing flapping, waddling, dancing |
| **Starlight Layered** | Layered | Yes | Yes | Head turn, hair physics, eyebrows & gestures |
| **Starlight** | Single-image | No | Yes | Simple single-image twin-tail model |

## Characters in Detail

### Hoodie v2

![Hoodie v2](../assets/models/hoodie.png)

Bearded coder in a black hoodie with glasses and a laptop. Reacts to keyboard activity and adopts ambient rim lighting from your OBS background scene using 6 sampling patches.

### Mina

![Mina](../assets/models/mina-layered.png)

Layered streamer model (`mina-layered`) with long dark hair, jacket, and denim shorts. Supports ambient lighting and keyboard gestures.

### Panda

![Panda](../assets/models/panda.png)

Seated panda with visible paws. Intentionally ignores keyboard activity — great for relaxed talk or gaming streams. Includes **Ear bounce**, **Paw lift**, and **Dance** controls.

### Red Duck

![Red Duck](../assets/models/red-duck.png)

Small puzzled red duck that flaps its wings, waddles, and dances.

### Starlight Layered

![Starlight Layered](../assets/models/starlight-layered.png)

Layered idol model featuring head rotation around the neck, damped spring hair physics, eyebrows, earrings, and sleeve gestures. Supports ambient lighting.

### Starlight

![Starlight](../assets/models/starlight.png)

Simpler single-image version of Starlight with twin tails — a good reference for how much motion is possible from a single PNG.

## Adding Your Own PNG Model

Drop a custom character folder into your local library or import a PNG from the command line:

:::os
@macos
```sh
# Library folder:
# ~/Library/Application Support/HoodTuber/models/

./dist/hoodtuber new path/to/image.png "My Avatar"
```
@windows
```powershell
# Library folder:
# %APPDATA%\HoodTuber\models\

.\dist\HoodTuber-Windows\hoodtuber.exe new path\to\image.png "My Avatar"
```
@linux
```sh
# Library folder:
# ~/.config/HoodTuber/models/

./dist/hoodtuber new path/to/image.png "My Avatar"
```
:::

Each model is described by a `character.json`, optional layer PNGs, and a WGSL shader. Changes to the active folder reload automatically. For full custom rigging, see [Create Your Own Model with AI](create-with-ai.md).
