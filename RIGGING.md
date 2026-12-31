# Character authoring for people and AI agents

This is the working manual for adding a character to HoodTuber. An agent with a reference image and this file should be able to start right away.

Contents

0. [Start here: ask before you build](#0-start-here-ask-before-you-build)
1. [Simple model or layered model](#1-simple-model-or-layered-model)
2. [Workspace, commands, installing](#2-workspace-commands-installing)
3. [Coordinates](#3-coordinates)
4. [Package format](#4-package-format)
5. [Signal graph](#5-signal-graph)
6. [Shaders](#6-shaders)
7. [Workflow A: simple model](#7-workflow-a-simple-model)
8. [Workflow B: layered model](#8-workflow-b-layered-model)
9. [Which tool for which effect](#9-which-tool-for-which-effect)
10. [Reusing Starlight Layered for a new character](#10-reusing-starlight-layered-for-a-new-character)
11. [Quality checks](#11-quality-checks)
12. [Mistakes that already happened](#12-mistakes-that-already-happened)

---

## 0. Start here: ask before you build

The two model types differ by roughly a factor of ten in work. Never pick one silently. When someone gives you a reference image, ask first, in their language:

> Should this be a **simple model** (your image stays a single PNG; head, eyes, mouth and breathing are animated by warping it, done quickly) or a **multilayer model** (the figure is rebuilt in layers and hidden areas are repainted; hair, jewelry, arms and brows move on their own, considerably more work)?

Ask in the same message:

1. **What should move?** For example hair, ribbons, arms or paws, ears, tail, props, eyebrows.
2. **Which gestures** should be buttons (Live actions)?
3. **May the image be sent to an image generation service?** Layered models need hidden areas painted. Uploading someone's artwork is their decision.
4. **Is the artwork theirs** or licensed for this use?

If they are unsure, recommend the simple model first. It is usable at once and nothing is wasted: the same reference image starts the layered build later.

---

## 1. Simple model or layered model

| | Simple (single PNG) | Layered (hybrid 2D rig) |
|---|---|---|
| Source art | The reference image itself, background removed | The reference is **inspiration and measure**. Elements are cut out and repainted |
| Layers | 1 | typically 8–14, at most 24 |
| Motion | warp of the one image | layers with hierarchy, pivots, springs, plus local warps |
| Hidden areas | cannot exist: nothing may move far | painted, so parts can overlap and separate |
| Head | small tilt and nod | tilt, nod, pseudo-3D turn |
| Hair | moves with the head | separate strands with physics |
| Arms | a few pixels | own layers, gestures |
| Eyebrows | painted on | own layer, follows expressions |
| Failure mode | stretching at large amplitudes | seams, halos, parts sticking to the wrong layer |
| Needs image generation | no | yes |
| Templates | `character/panda`, `character/starlight`, imported PNGs | `character/starlight-layered` |

The essential difference in method: **a simple model deforms a finished picture. A layered model is a puppet that has to be built.** For a puppet you must decide what the parts are, paint what lies behind each part, and only then animate. A layered model does not have to be pixel-identical to the reference. It has to be **consistent with itself**: same style, same light, same proportions on every layer.

---

## 2. Workspace, commands, installing

Everything here works with the installed program alone. `hoodtuber` stands for its full path, printed at the top of `hoodtuber guide` (in the app bundle: `HoodTuber.app/Contents/MacOS/hoodtuber`).

Work in a folder of your own, laid out as `work/character/<name>/` for packages and `work/tools/` for scripts. Never edit a template in place. `hoodtuber models` lists the library with the path of every character; use those folders as templates. The shipped characters appear there after the app has been started once.

The helper scripts need Python 3 with Pillow and NumPy. Save the ones you need:

```sh
hoodtuber guide layerlib.py > work/tools/layerlib.py   # also grid.py sheet.py cut_starlight.py cut_panda.py poses.json
```

`character/…`, `tools/…` and `examples/…` below are relative to that workspace (in the repository, to its root). The cut scripts are examples to adapt: their source plates are not shipped.

```sh
hoodtuber validate character/<name>
hoodtuber render   character/<name> job.json out_dir > report.json
hoodtuber bench    character/<name>
```

`validate`, `render` and `bench` need a Metal-capable Mac, but no OBS, microphone, Keychain or Syphon. They compile the same WGSL and run the same graph as the app. Invalid input returns a nonzero exit code with JSON on stderr. Use a fresh output directory per run; matching frame numbers are overwritten.

### Render jobs

```json
{"fps":60,"steps":[
  {"frames":90},
  {"pose":{"head":1},"frames":120},
  {"pose":{"yaw":-1,"mouth":0.7,"form":1},"frames":90},
  {"action":"Hair flip","frames":30},
  {"expression":"Wow","frames":60}
]}
```

- `fps` 20–120. State carries across steps. `frames` are simulation ticks. `every` saves intermediate frames; the last tick of a step is always saved.
- `pose` fixes the pose; omitted fields are zero. Signed: `head nod eyes hood arms yaw brow form`. 0–1: `mouth contact blink`, `taps:[l,r]`. Boolean: `wink`.
- Without `pose` the automatic animator runs. Then use `voice` (0–1), `typing`, `expression`, `action` (button label or signal name). Built-in actions need automatic pose.
- `lights`: 6 RGB triples (left top→bottom, right top→bottom) and intensity.
- The report lists every PNG with `bounds`, `visiblePixels`, the pose and all node values.
- PNGs use straight alpha. The optional top-level job field `outputScale` accepts 1 (1120 × 1120, default), 2 (2240 × 2240) or 3 (3360 × 3360). The renderer draws directly into the requested GPU target. Art coordinates and pose inputs stay unchanged.
- Spring nodes contain time-based idle motion, so compare two poses **at the same frame number in separate jobs**.

A ready-made job: `hoodtuber guide poses.json > poses.json`.

### Installing into the app

The library is `~/Library/Application Support/HoodTuber/models/<Folder>/`. The folder name is the model's id; `name` in `character.json` is what the picker shows.

```sh
hoodtuber new cutout.png "My Character"        # picture with transparent background -> simple model
hoodtuber install character/my-character       # validates the copy, then installs it
hoodtuber install character/my-character --replace
```

`install` never deletes: a replaced model goes to `replaced/` beside the library. Before `--replace`, compare the installed folder in case it was edited there directly. The app reloads changed files about every 300 ms and keeps the last valid scene if a file is broken.

### Working with the running app

```sh
hoodtuber status                    # selected and active model, render error, actions, sliders
hoodtuber select my-character       # waits until the model is shown, or reports why not
hoodtuber play "Wink"               # action label or expression name
hoodtuber snapshot now.png          # exactly what the app shows right now
```

`new` and `install` tell a running app about the new character. If `status` reports `"streaming": true`, viewers see every change: ask the user before `select` or `play`. A live picture differs from an offline render because of saved sliders (`modelSettings`), channels held by hand (`manualChannels`) and scene light; that is not a rig defect. If `running` is false, animation is paused. Never quit an app instance the user started.

---

## 3. Coordinates

Getting this wrong costs the most time. There are three spaces.

| Space | Range | Used by |
|---|---|---|
| Art | pixels of the 1254 × 1254 source square | `neck` and `face` in `character.json`, cut scripts, shader math `p` |
| Output UV | 0–1 from the top left of the rendered square | `pivot`, `offset`, `shift`, `bounds` |
| Render pixels | 1120, 2240 or 3360 per side | rendered PNGs, `bounds` in reports |

The **framing** belongs to the shader, not to the engine:

- `avatar.wgsl` of Starlight and the portrait shader use `p = (uv-0.5)*1400 + 627`. The art is shown with a margin around it, room for motion.
  - art → UV: `uv = (art-627)/1400 + 0.5`
  - a shift of *n* art pixels is `n/1400`
  - art → render pixel: `(art+73)*0.8`
- Panda Layered uses 1320 instead of 1400.
- The built-in `sprite` shader samples `uv` directly: the image fills the whole square. Then UV = art/1254.

**All layers of one package must use the same framing.** Do not mix `sprite` layers with a 1400-framed shader unless their PNGs are pre-scaled to match.

Positive `shift.x` moves right, positive `shift.y` moves down, positive `degrees` turns clockwise on screen. Inside a shader you move the *sample position*, so the sign flips: `p.x -= 5.0` moves the content 5 px **right**, `p.y += 5.0` moves it **up**.

---

## 4. Package format

A model is one folder.

| File | Required | Purpose |
|---|---|---|
| `character.json` | yes | the whole character: neck, face, layers, actions, sliders, signal graph, shader outputs |
| `avatar.png` | yes | full character: the only image of a simple model, the rim source of a layered one |
| other PNG | layered | one square, aligned image per layer; optional masks |
| `*.wgsl` | optional | package shader; `sprite` is built in |
| `plates/` | no | generated source material for the cut script. Not installed |

Unknown JSON fields are rejected everywhere, so typos fail loudly.

### character.json

```json
{
  "version": 2,
  "name": "My Character",
  "description": "One sentence shown in the model picker.",
  "icon": "icon.png",
  "keyboard": false,
  "ambient": true,
  "neck": [634, 563],
  "face": {
    "eyes": {"left": [560, 378], "right": [708, 378], "width": 44},
    "mouth": {"at": [634, 470], "width": 26, "curve": 6},
    "skin": "#ffe0d8"
  },
  "armLabel": "Arms",
  "breathLabel": "Breathing",
  "expressions": ["Neutral","Happy","Wow"],
  "actions": [],
  "controls": [],
  "nodes": [],
  "pulses": [],
  "outputs": [],
  "layers": []
}
```

- `keyboard`: the model reacts to typing. `ambient`: the model is lit by the OBS scene colors. If false the shader receives zero light.
- `expressions`: subset of `Neutral Happy Laugh Wow Smirk Tired Focused`, must contain `Neutral`. Omitted means all. Only these appear as buttons.

#### Layers (1–24)

```json
{"id":"hairL","image":"hair_l.png","shader":"avatar.wgsl","parent":"skull","z":-10,
 "pivot":[0.505,0.4129],"offset":[0,0],"scale":1,"rotation":0,"opacity":1,
 "params":[1,-1,0,0],"signals":["lagL1","lagL2","lagL3","curlL"],
 "bounds":[0.0,0.0,0.6,1.0],"rim":"avatar.png",
 "mask":null,"clip":null,
 "deformers":[{"input":"tilt","degrees":-3.6,"shift":[0.0157,-0.0129],"scale":0}]}
```

| Field | Meaning |
|---|---|
| `parent` | earlier layer in the array. The child inherits its whole transform |
| `z` | integer draw order, higher is in front. Equal values keep array order. Independent of `parent` |
| `pivot` | rotation and scale center, output UV |
| `deformers` | ≤16. Each adds `signal × degrees / shift / scale` |
| `params` | exactly 4 constants, read as `placement.params`. By convention `params[0]` is the part kind |
| `signals` | ≤4 graph signals, read as `placement.signals` |
| `bounds` | only pixels inside are shaded. Set by `write_bounds`; include motion margin |
| `rim` | image whose alpha defines the rim-light edge. Give all cut layers the full silhouette so cuts get no light seam |
| `mask` | grayscale: how strongly the layer's motion applies per pixel |
| `clip` | grayscale visibility |

A layer gets the `placement` uniform only if it has a parent, a non-default transform or opacity, mask, clip, deformers, params or signals. A shader that reads `placement` on a plain layer fails to compile.

#### Actions (≤32)

```json
{"label":"Look at camera","action":"LookAtCamera"}
{"label":"Hair flip","signal":"flip","duration":1.2,"alternate":true}
{"label":"Dance","signal":"dance","toggle":true}
```

Exactly one of `action` (built in: `LookAtCamera`, `Wink`, `NodYes`, `BurstTyping`) or `signal` (your own). A signal runs as a sin² envelope 0→1→0 over `duration` (0.05–60 s) and also provides `<signal>.left` and `<signal>.right`; `alternate` switches side on each press. Pressing again while it runs is ignored. `automatic` lets the running idle animation use it. Buttons appear in Live; the first nine also get the global hotkeys Ctrl+Option+1–9.

With `"toggle": true` a signal action is a switch instead of a one-shot: it stays on until it is pressed again. The signal fades to 1 and back to 0, it has no run time: `duration` is optional and only sets the fade time (default 0.5 s). In Live, switches (also `LookAtCamera` and `BurstTyping`) show a tick box that is ticked while on. `alternate` switches side each time it is switched on. Changing or reloading the model switches it off.

Built-in actions only change the common pose. Check that your model visibly reacts, otherwise replace them with a signal action.

#### Controls (≤12): sliders the model offers

```json
{"id":"hair","label":"Hair swing","min":0,"max":3,"default":1}
```

The value is the signal `ctl.hair`. Live shows the sliders under **Model settings** and stores them per model in `controls.json`. Multiply only the part you want adjustable, e.g. `waveL1 root - ctl.hair *`. Offer two to four meaningful sliders, not every constant.

#### Pulses (≤16): timed events

```json
{"id":"twitch","interval":6,"variation":2,"rate":0.7,"lead":0.3,"duration":0.25}
```

For ear flicks and similar. Requires `interval > |variation| + lead` and `lead ≥ duration > 0`.

### neck and face

All points are art coordinates (0–1254). Measure with `tools/grid.py`.

- `neck` (required) is the head pivot and the symmetry axis shaders use.
- `face` (optional) switches on the face animation. `eyes.left`/`right` are the eye centers, `eyes.width` and `mouth.width` 5–250, `mouth.curve` (-60–60) is the smile depth of the lip line, `skin` colors the closing eyelid. Leave the block out for a model without face animation.

Tuning the user should be able to change belongs in `controls` (above), not in constants.

---

## 5. Signal graph

All motion starts as named numbers.

| Signal | Range | Meaning |
|---|---|---|
| `time` | s | runs while the animation runs |
| `head` | -1..1 | **tilt** of the head in the picture plane |
| `yaw` | -1..1 | head **turned** away from the camera, + toward picture right |
| `nod` | -1..1 | + down |
| `eyes` | -1..1 | gaze, + right |
| `contact` | 0..1 | looking at the camera |
| `blink` | 0..1 | eyes closed |
| `wink` | 0/1 | a wink is running |
| `brow` | -1..1 | frown .. raised, follows the expression |
| `mouth` | 0..1 | opening, from speech |
| `form` | -1..1 | lip shape, round O/U .. wide I/E (microphone, optional) |
| `breath` | -1..1 | breathing |
| `arms`, `left`, `right` | | typing posture and last two hand taps |
| `autoArms`, `running` | 0/1 | flags |
| `ctl.<id>` | | your sliders |
| `<signal>` `.left` `.right` | 0..1 | your actions and pulses |

Sliders "Head turn" (yaw) and "Eyebrows" only appear when the package reads `yaw` or `brow`.

### Nodes (≤128)

```json
{"id":"waveL1","input":"root","hz":1.05,"damping":0.55,"paused":"root"}
```

`input` is a space-separated postfix formula. Operators: `+ - *`, `min max` (two values), `sin sq` (one), `cond yes no ?`. Numbers and signal names otherwise. There is no division. `head 0.5 * nod +` means half the tilt plus the nod.

- `hz` 0 passes the value through. Above 0 (≤8) a spring follows the input; `damping` 0–2 (1 = no overshoot, 0.1 = long swinging). `<id>.v` is its velocity.
- `kind` chooses what the node returns of that spring. `"spring"` (default) is the follower itself; see below for `trail` and `pendulum`.
- `hz` and `damping` may also be formulas, so a slider changes how heavy something feels: `"hz": "2 ctl.hairInertia - 1.3 *"`. A formula is clamped to 0.05–8 Hz, its damping to the range of the kind, so a slider cannot switch the spring off.
- `paused` is the value when animation is paused (default 0).
- Nodes run in order; a reference to a later node reads the previous step.
- Names use letters, digits, `.` and `_` and must be unique, including action signal names. An action `face` and a node `face` collide.

### Trail and pendulum

A character has things that are not driven by muscles: hair, earrings, chains, ribbons. They do not move on their own. They are carried along, stay behind and settle. `trail` and `pendulum` are nodes made for that. Both take as input **where the thing they hang from is** (a position, usually the horizontal position of the head or ear in art pixels) and derive the motion from how that position changes. You never feed them a velocity or an animation curve.

| | `trail` | `pendulum` |
|---|---|---|
| Question it answers | How far behind is it? | At which angle does it hang? |
| Returns | a distance in the units of the input | an angle in radians |
| While the input rests | 0 | 0 (hangs straight down) |
| Input grows (moves right) | negative (still left), returns to 0 | negative (weight left), swings through |
| After the input stops | creeps back without oscillating | swings to both sides and dies down |
| `hz` | required, above 0 | required, above 0 |
| `damping` | 1–2, default 1 | 0.01–2, default 0.15 |
| `length` | not allowed | required, 1–2000 |
| Typical use | hair, fur, loose cloth: soft and heavy | earrings, chains, charms, keys: hard and swinging |

#### How they work

Inside, both run the same spring as a `"kind":"spring"` node. It follows the input with frequency `hz` and `damping`. They differ only in what they return:

```
follower = spring(input, hz, damping)
trail    = follower - input
pendulum = atan((follower - input) / length)
```

- `hz` is how fast the thing catches up or swings. Low is heavy and lazy (0.6–1.3 for long hair), high is light and quick (1.5–3 for an earring). A trail gets **farther** behind with a lower `hz` or a higher `damping`.
- `damping` is how fast it comes to rest. A trail needs at least 1, so it cannot oscillate: after a movement in one direction it never passes 0 (if the input turns around and then stops, it can cross 0 once, slightly). A pendulum at 0.05 swings for several seconds, at 0.5 it barely swings twice.
- `length` is the distance from the pivot to the middle of the weight, in the same units as the input. A longer pendulum makes a **smaller** angle for the same movement. It does not change the tempo; that is `hz` alone. Set it to the drawn length, then adjust to taste.
- Both start at rest when the model loads or the animation resumes (springs further up the chain still restart from 0 and can move them briefly). While paused they return `paused` (default 0).
- `<id>.v` is the velocity of the inner spring, not of the returned value.

#### Building the input

The input has to contain every motion that carries the thing, otherwise it stays still while the head moves. Collect it in one pass-through node, in art pixels, using the factors your deformers and shader move the parent by:

```json
{"id":"earX","input":"face 17 * chestX + turn -7 * +"}
```

The names are examples: `face`, `chestX` and `turn` are nodes of the package, not built-in signals (those are `yaw`, `head` and the others in the table above). Here `face 17 *` is a head turn that shifts the face by up to 17 px, `chestX` the sideways step of the body and `turn -7 *` what a head tilt moves the ear. A rough value per motion is enough; points at the edge of the face move less than its middle. A trail or pendulum on a signal that already is an angle or runs from 0 to 1 works too, but then its output and `length` are in that unit.

A tilt of the head moves points far below the neck further than points close to it: about `0.01745 × degrees × distance` pixels. Mind the sign: positive layer `degrees` move points **above** the neck to the right and points **below** it to the left. So the roll is added for an ear above the neck (`earRoll 1.5 * +`) and subtracted for hair below it (`earRoll 3.5 * -`). Hair that hangs low wants its own input per depth.

#### Example: hair that is pulled after the head

```json
{"id":"headX","input":"face 8 * chestX +"},
{"id":"drag","input":"headX","kind":"trail","hz":"2 ctl.hairInertia - 1.3 *","damping":"ctl.hairDamping"},
{"id":"trail","input":"drag 0.26 * 7 min -7 max"}
```

The trail itself is the true distance. Strength and limit belong in the next node: here a quarter of the distance, at most 7. Hand `trail` to the hair layer in `signals` and move only the loose part, with a weight that is 0 at the roots:

```wgsl
let w = smoothstep(420.0, 900.0, p.y);   // roots stay, tips follow
p.x -= w * 3.5 * placement.signals.x;    // sampling left of p moves the picture right
```

The gain of the node times the factor in the shader is the share of the true distance that is drawn (here 0.25 × 3.5 ≈ 0.9). Above 1 the tips move against the head instead of staying behind it. Layers that overlap (left, middle and right back hair) must use the same signal and the same weight, or gaps open where they meet.

#### Example: an earring on a chain

A pendulum hanging from another pendulum makes a chain. The second one hangs from the end of the first, so its input is the first pivot plus where the chain has swung to:

```json
{"id":"chainA","input":"earX","kind":"pendulum","hz":1.5,"damping":0.06,"length":18},
{"id":"ringX","input":"earX chainA sin 14 * +"},
{"id":"ringA","input":"ringX","kind":"pendulum","hz":2.1,"damping":0.05,"length":14}
```

`14` is the drawn length of the chain. Give the two different `hz` so they do not move in lockstep. Both angles are measured from vertical. The shader turns the whole earring about the stud by the first angle, then the ring about the joint by the difference:

```wgsl
// signals: chainA, ringA
p = turn_about(p, stud, placement.signals.x);                               // chain and ring
let q = turn_about(p, joint, placement.signals.y - placement.signals.x);    // ring only
// sample the chain at p (above the joint) and the ring at q (below it)
```

A positive angle moves what hangs below the pivot to the right. If the layer is a child of a rotating head layer, add the head roll to the first turn, or the earring tilts with the head instead of hanging down: `turn_about(p, stud, 0.01745 * rollDegrees + placement.signals.x)`, with `rollDegrees` the sum of the layer `degrees` of the head. Leave margin in the layer `bounds`: a swinging part that reaches outside is cut off.

#### Sliders for inertia and damping

`hz` and `damping` accept a formula, so a slider in **Live → Model settings** can change how something feels. A formula is clamped (`hz` 0.05–8, `damping` to the range of the kind) and cannot switch the spring off. There is no division, so "more inertia = lower `hz`" is written as a subtraction:

```json
"controls": [
  {"id":"hairInertia","label":"Hair inertia","min":0.4,"max":1.6,"default":1},
  {"id":"hairDamping","label":"Hair damping","min":1,"max":2,"default":1}
]
```

With `"hz":"2 ctl.hairInertia - 1.3 *"` the default gives 1.3 Hz, the slider at 1.6 gives 0.52 Hz (heavy) and at 0.4 gives 2.1 Hz (light).

#### Tuning and checking

| What you see | Change |
|---|---|
| Moves as if glued to the head | input misses that motion, or `hz` too high |
| Wags or bounces | use `trail` instead of `pendulum`, or raise `damping` |
| Keeps swinging for seconds | raise `damping` (pendulum) |
| Drifts far away, detaches from the layer above | lower the gain after the trail, or raise `hz`; weight the shader from 0 at the roots |
| Flat, abrupt stop at the far end | the `min`/`max` limit after the trail is hit: lower the gain |

#### Keeping the lower edge level

A body layer that rotates also tilts the cut-off lower edge of the art. In a layer shader `in.uv` turns with the layer. Pass the original normalized vertex UV in a separate varying to mark a fixed floor at any render resolution. Starlight Layered cuts below that row and, in `sample_art`, repeats the last row of art so that the rising side still reaches the floor.

Stills do not show motion. Render a job that switches the pose and saves a frame every few steps, and read the node values from the report to see how large the swing is and how long it takes to settle.

### Recipes

| Effect | Formula idea |
|---|---|
| Smooth, calm posture | `head` → spring `hz` 0.6, damping 1.0 |
| Idle sway | `time 0.23 * sin 0.22 *` added to the posture node |
| Calm down while looking at camera | multiply idle terms with `1 contact 0.85 * -` |
| Hair lag (follow-through), older method in Starlight Layered; for new characters use `kind: trail` | hair is passive: put where rigid head and body motion would carry it in a node (`swayMid`, `swayTip`: deformer effect in art pixels), let springs follow it (mid ~0.8 Hz; tips two stages ~0.6–0.8 Hz, low damping), then `lag = spring sway - 0.04 *` with hz 8 |
| Left and right independent | give them different `hz`; no large free-running sines; only a small breeze that grows with motion (`flow` in Starlight Layered), different per strand |
| Stretching curls | drive from velocities: `pitch.v`, `tilt.v`, `turn.v` |
| Gesture | action signal → spring (hz 2–4) → deformer or shader signal |
| Repeated nod | `yes time 12.5 * sin 0 max *` |

### Outputs (≤11)

`outputs` are formulas passed to every shader: the first four fill `u.hair`, the next four `u.body`, numbers nine to eleven `u.extra.y`, `.z`, `.w`. Starlight reads arm pose from `u.body.xy` and lip shape from `u.extra.w`. A layered shader usually needs few outputs and uses per-layer `signals` instead.

---

## 6. Shaders

`sprite` draws a layer unchanged; transforms and deformers still apply. Use it when a part only moves rigidly.

A package shader is a complete WGSL file. Copy an existing one. Keep:

- the `Uniforms` push constant and group 0 bindings (`art_tex`, `rim_tex`, `samp`),
- the vertex stage `vs_main`,
- exactly the signature `@fragment\nfn fs_main(in: VsOut) -> @location(0) vec4<f32>`. For layers with placement the engine renames it to `shade_layer` and wraps it with the transform, mask and clip (`crates/hoodtuber-engine/src/shaders/layer.wgsl`).

Output is premultiplied alpha.

```
u.lights[6]        scene colors       u.skin_lighting  skin rgb, light strength
u.motion0          head nod eyes contact
u.motion1          blink mouth breath face
u.taps_eye         tapL tapR eyeWidth mouthWidth
u.eyes_lr          left.xy right.xy   u.lip_neck       mouth.xy neck.xy
u.extra            curve, outputs 9–11
u.hair, u.body     outputs 1–8
placement.params   the layer's params placement.signals  the layer's signals
```

The usual pattern is one shader for all layers, branching on `params[0]`. The renderer compiles it for each layer with its `params` filled in and leaves out the branches a layer never takes, so parts do not slow each other down. Return as soon as `sample_art` finds an empty pixel (`c.a <= 0.0`) and compute shadows and paint only after that: most of a layer is empty.

```wgsl
let kind = i32(placement.params.x + 0.5);
var p = (in.uv-0.5)*1400.0+627.0;          // art coordinates
if kind == 5 { /* move p for this part */ }
return sample_art(p);
```

Warp with soft weights (`band`, `smoothstep`) so attached ends stay still. Parts that touch must receive the same posture warp or a gap opens.

Procedural face features (in the skull part): eyelids close over a separately sampled iris that moves with `eyes`; the mouth draws lips, inner mouth, teeth and tongue from `face.mouth`, `mouth` and `form`. They need a skull layer with a **closed, neutral mouth and open eyes**.

---

## 7. Workflow A: simple model

1. **Prepare the art.** Square PNG with transparency, ideally 1254 × 1254, static, ≤4096 px and ≤12 MiB. Front view, closed mouth, open eyes, the whole upper body with some air at the edges. Remove the background (check hair edges over dark and light).
2. **Fastest path:** `hoodtuber new cutout.png "Name"` (the user can also use **Upload PNG…**). This creates a package with the generic portrait shader (head tilt and nod, gaze, blink, mouth, breathing, light rim, typing).
3. **Add `face`** to `character.json` (an import has none, so face animation is off) and adjust `neck`. Measure with
   `python3 tools/grid.py avatar.png grid.png 300 250 950 800 2`
4. **Render** `examples/poses.json` and look at eyelids, mouth position, neck transition.
5. **Optional polish:** copy the folder into `character/<name>/`, add nodes, actions and controls, or edit the shader (`character/panda/avatar.wgsl` shows character-specific warps such as ears).

Without code, a single image can also be a one-layer package:

```json
{
  "version": 2, "name": "Practice", "neck": [627, 740],
  "nodes": [{"id":"sway","input":"head","hz":1.8,"damping":0.65}],
  "layers": [{"id":"base","image":"avatar.png","pivot":[0.5,0.65],
              "deformers":[{"input":"sway","degrees":5}]}]
}
```

This uses `sprite`: it rotates the whole picture and has no face animation.

Keep amplitudes small. Anything that needs to reveal what is behind it calls for workflow B.

---

## 8. Workflow B: layered model

### 8.1 Plan the parts

Look at the reference and list every element that moves differently from its neighbour. For each: what is its parent, is it in front or behind, where does it rotate, **what is hidden behind it**.

Rules of the hierarchy:

- Children follow parents. Skull is a child of the body; hair, bows, earrings and brows are children of the head.
- The head is a ball on top of the neck. The skull layer **ends at the jaw line**; the neck belongs to the torso, has a smooth stump and stays almost straight.
- Hair is at least two things: scalp hair that sits on the skull, and hanging strands that swing. Side locks in front of the body are a third.
- Anything hanging (tails, ribbons, earrings, pendants) gets its own layer with the pivot at its attachment.
- Arms get their own layers including the shoulder part; the torso must be complete behind them.

Starlight Layered as reference (back to front):

| z | layer | kind | parent | painted from | motion |
|---|---|---|---|---|---|
| -10 | hairL, hairR | 1 | skull | tails plate | mid and tips follow head and body late (`sway*` springs), stretch; counter-rotate so they hang; root follows the head |
| -9 | strandL, strandR | 1 | skull | drawn by `tools/deco_strands.py` | loose locks over the tails, lighter springs of their own |
| -5 | curtain | 10 | skull | filled color | stays behind neck |
| 0 | body | 2 | – | torso plate | lean, shoulders |
| 1 | sleeves | 3 | body | bald plate minus torso | arms, hem, shrug |
| 2 | skull | 4 | body | bald plate | tilt, turn, nod, face features |
| 3 | cap (scalp hair) | 9 | skull | cap plate | small lag, turn |
| 3 | brows | 11 | skull | drawn by the cut script | raise, frown, wink |
| 4 | locks | 5 | cap | original | pendulum |
| 5 | bows | 6 | skull | original | swing, turn |
| 6 | earrings | 7 | skull | original | pendulum |
| 7 | pendants | 8 | body | original | swing, follow sleeves |

For an animal or a simpler figure see `tools/cut_panda.py` (ears, body, head, two paws) and for a prop in the foreground `tools/cut_hoodie.py` (body, arms, glasses, laptop). Running a script writes its layered package to `character/<name>-layered`.

### 8.2 Paint the hidden areas

A layer can only move if something exists behind it. Blurred or color-extrapolated fills are acceptable only for narrow slivers. For larger areas generate **plates**: edited versions of the reference with one group of elements removed.

Get permission first (section 0). Any image editing model that keeps framing works. Use the image tool you have. One recipe that worked, with Google's Nano Banana through the Antigravity CLI:

1. Put the character on pure green, because editing models return no alpha:
   ```python
   from PIL import Image
   a = Image.open('avatar.png').convert('RGBA')
   bg = Image.new('RGBA', a.size, (0,255,0,255)); bg.alpha_composite(a)
   bg.convert('RGB').save('character_green.png')
   ```
   Use an accent color the character does not contain (magenta for green characters; adapt the key in the cut script).
2. Run from a fresh temporary folder:
   ```sh
   agy -p "Do not run any shell commands and do not inspect the file system. Use only your built-in image generation tool to edit the attached image, passing it as the input image. Keep canvas, framing, scale, the position of everything that remains, and the pure green background exactly unchanged, same anime art style. @character_green.png : <TASK> Image name: <name>. Then reply with the absolute path of the generated image." --add-dir "$PWD" --print-timeout 6m
   ```
   Never pass `--dangerously-skip-permissions`. Results appear under `~/.gemini/antigravity-cli/brain/`. "503 capacity" errors are common: retry after 90 s. **Always attach the complete character** as reference.
3. Save the results to `plates/` and resize to 1254 × 1254 (Lanczos). Verify alignment by overlaying on the original; regenerate if anything shifted or changed size.

Prompts that worked (adapt the nouns):

| Plate | TASK |
|---|---|
| bald | Remove ALL hair completely, and also the hair ribbons, hair clip and earrings, showing the same character bald: smooth round skull, full forehead, both ears, eyebrows, eyes, nose, mouth, neck, shoulders and dress fully painted. Base layer of a 2D puppet rig. |
| cap | Remove ONLY the two long tails, all long strands that hang below the chin and the ribbons. Keep the hair on the head (crown, bangs, short side locks ending at chin height) with a clean complete silhouette, and paint ears, neck, shoulders and dress that become visible. |
| torso | Make the TORSO base layer: remove the whole head with face, chin, hair and earrings so the image ends in a smooth, straight, evenly lit neck stump with no chin and no chin shadow. Remove BOTH arms and sleeves completely and paint the complete torso underneath. |
| hair only | Keep ONLY the hair of the long tails including colored streaks. Remove face, head, body, skin, clothes, ornaments, ribbons, bangs; no outline, halo or shadow of the body may remain. Paint the hair completely where body and head hid it, and let every strand end in a clean sharp tip. |
| no arms (animal) | Remove both front paws completely AND every drop shadow that arms and head cast onto the body, so chest and belly are clean, evenly lit fur. |

Ask for one change per plate. Shadows cast by a moving part belong to that part, not to the layer below: remove them from the plate and bake them into the moving layer (`cast()` in `tools/cut_panda.py`).

### 8.3 Cut the layers with a script

Write `tools/cut_<name>.py` so the layers can be rebuilt at any time; `tools/cut_starlight.py` is the template. Never edit layer PNGs by hand only.

`tools/layerlib.py` offers:

| Function | Use |
|---|---|
| `load`, `save` | float RGBA 0–1 |
| `despeckle` | drop dust left by background removal |
| `polygon`, `ellipse` | antialiased masks from traced outlines |
| `smooth` | soft threshold for color keys (hair vs skin vs cloth) |
| `morph` | grow (+) or shrink (−) a mask |
| `blur`, `fill` | soften; extrapolate color into small hidden slivers |
| `Stack.add` | peel layers from front to back so that the rest pose composites back to the original |
| `underlay`, `over`, `check_rest` | lower layers, compositing, difference to the original |
| `write_bounds` | scissor rectangles into `character.json` (pass `offset_scale` for a framing other than 1400) |

Typical order in the script: trace polygons → build masks for front ornaments from the original → take skull, cap, torso and tails from the plates (key out green, neutralize green fringes) → save layers → `write_bounds`. Keep `avatar.png` (the original) in the package as `rim` source.

Trace coordinates on a grid:

```sh
python3 tools/grid.py avatar.png g.png 300 100 950 700 2      # x0 y0 x1 y1 zoom
python3 tools/grid.py skull.png s.png 500 300 770 420 5
```

Check every layer **alone** on a flat background: no foreign pixels (lashes in the hair, body outline in the tails), no missing tips, clean closed edges.

### 8.4 Assemble and rig

1. `neck` and `face`: measure on the skull layer.
2. `character.json`: layers with `parent`, `z`, `params`, pivots converted to output UV (section 3). Write `"bounds"` last via the cut script.
3. Start **static**. Render neutral and compare with the reference.
4. Add motion one group at a time and render extremes after each: head (tilt, nod, turn) → body and breathing → face (blink, gaze, mouth, brows) → hair and hanging parts → arms → actions → sliders.

### 8.5 How the motions are built

- **Head tilt:** `skull` deformer rotates about the top of the neck (Starlight: -5° turn node, +4° tilt node). Posture nodes are slow (`hz` 0.6, damping 1). The face must not slide inside the head outline.
- **Hanging hair on a tilting head:** the tail layer counter-rotates so it keeps hanging, and shifts by the displacement of its attachment, so one side rises and the other drops with its ribbon. Attachment displacement for a head rotation of θ about pivot P, with r = root − P: `dx = -sin θ · r.y`, `dy = sin θ · r.x` (art pixels, divide by 1400).
- **Head turn (pseudo 3D):** in the shader `p.x -= yaw * K * (1 - across²)` with `across = (p.x - neckX)/radius`, faded out at the chin: the middle travels, the outline stays, the far side narrows. Scalp hair uses a slightly larger K and radius than the face; bows and hanging parts in front move with the turn, parts behind against it. Keep it small; larger angles need redrawn art.
- **Nod:** combine a small downward `shift` of the skull with an extra downward shift of the face features.
- **Eyebrows:** own layer above the fringe. Erase the painted brows from **every** other layer including generated plates. One signal raises the arch; negative values lower the inner ends and pull them together.
- **Eyes and mouth:** procedural in the skull part, see section 6. `form < 0` narrows and rounds the lips, `form > 0` widens them; at 0 the result must be unchanged.
- **Arms:** shift forearms and hands with a weight that is zero at the shoulder. Accessories hanging on a sleeve must receive the same offset.
- **Actions:** combine several signals for one gesture. A shrug is shoulders up, forearms up and out, head cocked, brows raised.

---

## 9. Which tool for which effect

| I want | Use |
|---|---|
| a part to rotate or slide rigidly | `deformers` with `pivot` (shader `sprite` is enough) |
| a part to follow another | `parent` |
| something in front of / behind | `z` |
| bending, squash, curl stretch, sleeve hem | package shader with soft weights |
| motion strength painted per pixel | `mask` (grayscale PNG; view it in Studio) |
| hide a region | `clip` |
| delayed, swinging motion | spring `nodes`, chained for waves |
| a button | `actions` with `signal` |
| random twitches | `pulses` |
| a setting for the user | `controls` |
| blink, gaze, mouth, lip shape | procedural face in the skull shader + `face` |
| scene lighting on the character | `ambient: true`, `rim` set to the outline of the assembled figure (`silhouette.png` from the cut script), `ambient_light()` from `starlight-layered/avatar.wgsl`. It is a backlight on the edges and needs no painted highlights |
| typing reaction | `keyboard: true`, `left`/`right` signals |
| a new input or operator | requires a Rust change in `crates/hoodtuber-rig/src/graph.rs` |

**Studio** is read-only: it shows each layer with its pivot and masks, plus bindings, face landmarks, springs and actions. All authoring happens in the files.

No character-specific logic goes into Rust. If something cannot be expressed in the package, add a generic, documented capability.

---

## 10. Reusing Starlight Layered for a new character

This works well for a front-facing anime girl with similar anatomy. Structure, spring graph, kinds and actions can stay; **all coordinates must be re-measured**.

```sh
cp -R character/starlight-layered character/nova-layered
rm -r character/nova-layered/plates && mkdir character/nova-layered/plates
cp tools/cut_starlight.py tools/cut_nova.py
```

Change, in this order:

1. Reference image as `avatar.png`, preferably scaled so the eyes are near (560, 378)/(708, 378) and the chin near y 540. The closer the proportions, the fewer numbers change.
2. New plates (8.2).
3. `tools/cut_nova.py`: paths, the polygons `BODY SLEEVE_L SLEEVE_R HEAD FACE RIBBON COLLAR LOCK BROWS` (brow color too), the mirror axis 634, jewel boxes, the face cleanup zone, the hair split at x 634.
4. `neck` and `face`.
5. `character.json`: `name`, every `pivot`, deformer `shift`s that compensate root displacement, `bounds` (rewritten by the script). Delete layers, nodes and actions the character does not have (no bows: remove the `bows` layer and `bowL`/`bowR`).
6. `avatar.wgsl`. Its constants are tied to Starlight:

| Kind | Constants to adapt |
|---|---|
| shared | framing 1400/627; torso band (225–320 wide, y 776); chest y 865 |
| 1 tails | hair from y 230, length 900; lag 25 px; stretch 15 px |
| 2 body | shoulder band ±215 at y 700; neck lean 480–610 |
| 3 sleeves | arm axis `259+0.125*(y-700)`; shoulder fade 790–962; hem 990–1230; shrug 770–1000; dance swing fade 770–1050; art ends at row 1248, mirrored from 1243 with shear 0.45 while raised |
| 4 skull | turn radius 170, chin fade 530–640; face box 106–201 around y 394; eye box in `e` space 76×48, lash zone 57×37 |
| 5 locks | pendulum y 520–750 |
| 6 bows | knots x 443/813, y 152; spread 30–230 |
| 7 earrings | pivots (519,454)/(746,454), just below the lobes |
| 8 pendants | pivots (634,652), (387,972)/(869,972); cut-off `y>780 && x<160` |
| 9 cap | turn radius 205 |
| 11 brows | inner/outer fade 36–100 px from the axis; raise and frown amounts |

`neck.x` is the symmetry axis in the shader and comes from `character.json`; the constants above do not.

Delete branches for parts that no longer exist. A very different body (animal, chibi, side view) is better started from the panda cut script or from an empty layer list.

---

## 11. Quality checks

```sh
python3 tools/sheet.py sheet.png --bg 30a050 --crop 200,40,1060,900 --size 800 \
  out/frame-000090.png:front out/frame-000210.png:tilt
```

`--crop` uses pixels of the input image (render pixels = `(art+73)*0.8` for 1400 framing). `--bg` takes `checker white black gray green` or `RRGGBB`.

Look at, over light, dark and green backgrounds:

- [ ] neutral matches the intended character; no seams or color steps between layers
- [ ] each extreme of tilt, turn, nod, gaze, blink, mouth, form, brow, arms, and two combined extremes
- [ ] neck closed, no gap under the jaw, neck not cut through
- [ ] face features stay inside the head outline; brows and lashes move, none stay frozen in the hair
- [ ] no doubled lines (an element still painted on a lower layer)
- [ ] no hair pixels stuck on the body, no body outline in the hair, strands end in tips
- [ ] shadows move with their caster
- [ ] attached things stay attached (ribbons on tails, pendants on sleeves)
- [ ] every action is clearly visible within its duration
- [ ] idle motion is calm, left and right independent, nothing twitches without cause
- [ ] `validate` ok, `bench` well under 2 ms per frame

**Then check in the running app.** Offline renders share the shaders and graph but not the app's render loop, input handling or timing. Motion can only be judged live. Say clearly what you verified in stills and what the user still has to try. Don't produce preview videos unless asked.

---

**Picture for the picker.** Every shipped character needs `icon.png` (square, 256 px, head and shoulders) plus `description`; for characters shipped with the app, the repository tests require the icon. Render a frame with `hoodtuber render` and crop it.

## 12. Mistakes that already happened

| Symptom | Cause and fix |
|---|---|
| Parts move but background is empty or smeared | hidden area never painted: generate a plate |
| Hair tips stay on the dress | tails cut from the original: use a hair-only plate |
| Body halo moves with the hair | same |
| Neck shows a cut line when the head moves | skull contained half the neck: end at the jaw |
| Face moves inside a fixed head outline | face warp too strong; rotate the whole head instead |
| Lashes or brows stay still | pixels left in the hair layer: clean the face zone |
| Doubled eyebrow | the generated plate had its own brows: erase there too |
| Drop shadow stays on the belly | shadow is part of the moving layer, not the body |
| Ghost jewelry on the dress, lash tips on closed eyes | mask or kind branch too wide |
| Tails swing together, hair jumps by itself | shared springs or free sines: separate `hz`, different damping, follow head and body motion (only a small motion-scaled breeze) |
| A slider barely does anything | idle sines are larger than the slider term, or two deformers cancel |
| A button does nothing visible | spring too slow for the event, amplitude a few pixels, or built-in action without a matching package reaction |
| Ribbons static during head turn | every part near the head needs its share of the turn |
| `Unknown signal` after adding features | old binary: rebuild and restart |


### Mina portrait textures

Run `python3 tools/cut_mina.py` to rebuild the complete character from its plates. The portrait pass in `tools/mina_portrait.py` registers the frontal eye sheet, blink poses, brows, cheeks, mouth and fringe in a shared head space. Each `_hd.png` is a 1254-pixel square centred at (627, 246) in art coordinates. For those layers `params[2]` specifies the covered width in art units (362 for the face, 440 for the cap). The shader converts only the art lookup to local UV. The rim map, pivots, deformation and scissor bounds remain in full-body space.
