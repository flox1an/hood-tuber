#!/usr/bin/env python3
"""Writes the reproducible CLI jobs used to compare original and layered packages."""
import json, pathlib

root = pathlib.Path(__file__).resolve().parents[1] / "examples"
warm_cool = [0.2,0.5,1, 0.3,0.6,1, 0.1,0.4,0.9, 1,0.5,0.2, 1,0.35,0.3, 0.9,0.6,0.1, 1]

POSES = [  # name, pose, lights
    ("neutral", {}, None),
    ("head_left", {"head": -1}, None),
    ("head_right", {"head": 1}, None),
    ("nod_up", {"nod": -1}, None),
    ("nod_down", {"nod": 1}, None),
    ("contact", {"contact": 1}, None),
    ("gaze_left", {"eyes": -1}, None),
    ("gaze_right", {"eyes": 1}, None),
    ("eyes_closed", {"blink": 1}, None),
    ("eyes_half", {"blink": 0.5}, None),
    ("mouth_mid", {"mouth": 0.45}, None),
    ("mouth_max", {"mouth": 1}, None),
    ("breath_max", {"hood": 1}, None),
    ("breath_min", {"hood": -1}, None),
    ("arms_left", {"arms": -1, "taps": [1, 0]}, None),
    ("arms_right", {"arms": 1, "taps": [0, 1]}, None),
    ("extreme_a", {"head": 1, "nod": 1, "hood": 1, "eyes": 1, "mouth": 1, "arms": -1, "taps": [1, 0]}, None),
    ("extreme_b", {"head": -1, "nod": -1, "hood": -1, "eyes": -1, "blink": 1, "arms": 1, "taps": [0, 1]}, None),
    ("lit", {}, warm_cool),
    ("lit_extreme", {"head": 1, "hood": 1, "taps": [1, 0], "arms": -1}, warm_cool),
]

def step(pose, lights, frames):
    s = {"pose": pose, "frames": frames}
    if lights:
        s["lights"] = lights
    return s

# Every pose starts from fresh springs that are settled for two seconds.
(root / "all-poses.json").write_text(json.dumps(
    {"fps": 60, "steps": [step(p, l, 120) for _, p, l in POSES]}, indent=1) + "\n")
(root / "pose-names.json").write_text(json.dumps([n for n, _, _ in POSES]) + "\n")

def motion(actions, lights=None):
    steps = []
    def add(frames, **kw):
        s = {"frames": frames, "every": 2, **kw}
        if lights:
            s["lights"] = lights
        steps.append(s)
    add(180)                                  # idle
    add(90, voice=0.55); add(20); add(60, voice=1.0)   # talking
    add(120, expression="Laugh")
    add(30, expression="Neutral")
    add(120, action="Nod yes")
    add(60, action="Wink")
    for a in actions:
        add(200, action=a)
    add(90, pose={"head": -0.9}); add(90, pose={"head": 0.9})   # springs
    add(90, pose={}); add(45, pose={"nod": 0.9}); add(90, pose={})
    add(45, pose={"blink": 1}); add(60, pose={})
    return {"fps": 60, "steps": steps}

(root / "motion-starlight.json").write_text(json.dumps(motion(["Sleeve motion"]), indent=1) + "\n")
(root / "motion-panda.json").write_text(json.dumps(motion(["Raise paw", "Raise paw"]), indent=1) + "\n")
(root / "motion-hoodie.json").write_text(json.dumps(motion(["Fast typing"], warm_cool), indent=1) + "\n")

def showcase(actions):
    steps = [{"frames": 60, "every": 2}]
    for name in actions:
        steps.append({"frames": 190, "every": 2, "action": name})
    return {"fps": 60, "steps": steps}

(root / "showcase-panda.json").write_text(json.dumps(showcase(["Raise paw", "Wave", "Both paws", "Paws together", "Paw to face", "Wave"]), indent=1) + "\n")
(root / "showcase-starlight.json").write_text(json.dumps(showcase(["Nod yes", "Hair flip", "Sleeve motion", "Hair flip", "Sleeve motion"]), indent=1) + "\n")
