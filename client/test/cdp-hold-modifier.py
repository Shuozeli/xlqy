#!/usr/bin/env python3
"""Hold or release one modifier key on a Pwright tab over loopback CDP.

`pwright click-at --modifier` sends keyDown, the click and keyUp back to
back, so a 60 fps game sees all of them in one frame and its per-frame
modifier state (bevy_egui `ModifierKeysState`) already reads "released".
Holding the key across separate commands reproduces a real held Ctrl.

usage: cdp-hold-modifier.py <pwright-state-dir> down|up [Control|Shift|Alt]
"""
import asyncio
import json
import sys
import urllib.request
from pathlib import Path

import websockets

KEYS = {"Control": (2, "ControlLeft", 17), "Shift": (8, "ShiftLeft", 16), "Alt": (1, "AltLeft", 18)}


async def main(state_dir: str, action: str, key: str) -> None:
    state = json.loads((Path(state_dir) / ".pwright/state.json").read_text())
    cdp = state["cdp_url"].rstrip("/")
    if not cdp.startswith(("http://127.0.0.1:", "http://localhost:")):
        raise SystemExit("refusing a non-loopback CDP endpoint")
    with urllib.request.urlopen(f"{cdp}/json") as response:
        targets = json.load(response)
    target = next(t for t in targets if t["id"] == state["target_id"])
    modifiers, code, virtual_key = KEYS[key]
    event = {
        "type": "rawKeyDown" if action == "down" else "keyUp",
        "modifiers": modifiers if action == "down" else 0,
        "key": key,
        "code": code,
        "windowsVirtualKeyCode": virtual_key,
    }
    async with websockets.connect(target["webSocketDebuggerUrl"], max_size=None) as socket:
        await socket.send(json.dumps({"id": 1, "method": "Input.dispatchKeyEvent", "params": event}))
        while json.loads(await socket.recv()).get("id") != 1:
            pass


if __name__ == "__main__":
    asyncio.run(main(sys.argv[1], sys.argv[2], sys.argv[3] if len(sys.argv) > 3 else "Control"))
