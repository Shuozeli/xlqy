#!/usr/bin/env python3
"""Long-play resource soak (「玩久了就卡住了」) in the real browser.

One page plays for ``--minutes`` without a reload, against a local server
seeded from ``long-play-soak.world.json``. Each cycle it:

1. changes 画面缩放 and 界面缩放 in 系统设置 with the real pointer;
2. opens and closes 背包, 活动中心, 宝石镶嵌, 一键分解 and a set of
   ordinary windows, and sends a chat line;
3. walks to a 杭州城 exit, fights, picks up and gathers on the far map for
   ``--field-seconds``, and walks back through the return portal;
4. every ``--relog-every`` cycles leaves (退出游戏) and logs in again in the
   same page; every ``--reconnect-every`` cycles closes the game socket so the
   client reconnects.

Every ``--sample-seconds`` it records the page's resource census
(``window.xlqy_resource_probe()``: WASM memory, ECS entities, image assets,
egui textures, render-registry maps, inboxes, asset stream), the JS heap, DOM
nodes, live blob URLs, frame time p50/p95, and the RSS of the dedicated
Chrome renderer/GPU processes and of the server (``--server-pid``).

The report (``samples.jsonl``, ``report.json``) is test-only JSON.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import math
import random
import subprocess
import time
import traceback
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

HERE = Path(__file__).parent


def load(name: str, file: str):
    spec = importlib.util.spec_from_file_location(name, HERE / file)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


US = load("ui_scale_pwright", "ui-scale-pwright.py")
EI = US.EI
ER = US.ER

ACCOUNT = "long-play-account"
PASSWORD = "dev"
CHARACTER = "Art长玩甲"
CITY = "杭州城"
R = "JSON.parse(window.xlqy_render())"
PROFILE_MARKER = "Chrome CDP"
# 杭州城 exits (portal quad centres) and the matching return portals.
TRIPS = [
    ("仙霞岭", (270, 19039), (25357, 11258)),
    ("天台山", (27786, 19036), (268, 304)),
    ("天目山", (385, 314), (25288, 19088)),
]
WINDOWS = ("Character", "Skill", "Task", "Friend", "Team", "PlayerLog", "TopTen", "NpcSearch")
INSTRUMENT_JS = r"""
(()=>{
  if (window.__soak) return 'present';
  const soak = window.__soak = {deltas: [], last: 0, sockets: [], blobs: new Set(), created: 0};
  const tick = t => {
    if (soak.last) soak.deltas.push(t - soak.last);
    soak.last = t;
    if (soak.deltas.length > 40000) soak.deltas.splice(0, 20000);
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  const create = URL.createObjectURL.bind(URL), revoke = URL.revokeObjectURL.bind(URL);
  URL.createObjectURL = o => { const u = create(o); soak.blobs.add(u); soak.created++; return u; };
  URL.revokeObjectURL = u => { soak.blobs.delete(u); return revoke(u); };
  const Native = window.WebSocket;
  window.WebSocket = class extends Native {
    constructor(...args) { super(...args); soak.sockets.push(this); }
  };
  return 'installed';
})()
"""
PAGE_SAMPLE_JS = r"""
(()=>{
  const soak = window.__soak, d = soak ? soak.deltas.splice(0) : [];
  const sorted = d.slice().sort((a, b) => a - b);
  const q = p => sorted.length ? sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))] : null;
  const m = performance.memory || {};
  let probe = null;
  try { probe = JSON.parse(window.xlqy_resource_probe()); } catch (e) { probe = {error: String(e)}; }
  let session = null;
  try { session = JSON.parse(window.xlqy_session_state()).screen; } catch (e) {}
  return {
    frames: d.length, frame_p50_ms: q(0.5), frame_p95_ms: q(0.95), frame_max_ms: sorted.at(-1) ?? null,
    js_heap_used: m.usedJSHeapSize ?? null, js_heap_total: m.totalJSHeapSize ?? null,
    dom_nodes: document.getElementsByTagName('*').length,
    audio_elements: document.getElementsByTagName('audio').length,
    live_blob_urls: soak ? soak.blobs.size : null, created_blob_urls: soak ? soak.created : null,
    sockets_seen: soak ? soak.sockets.length : null,
    open_sockets: soak ? soak.sockets.filter(s => s.readyState <= 1).length : null,
    resource_entries: performance.getEntriesByType('resource').length,
    screen: session, probe,
  };
})()
"""


def dump(path: Path, value: object) -> None:
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def page_url(options) -> str:
    query = {
        "locale": "zh",
        "asset-base": options.asset_base.rstrip("/"),
        "ws-url": options.ws_url,
        "server-http-base": options.backend_url.rstrip("/"),
        "account": ACCOUNT,
        "password": PASSWORD,
        "char": CHARACTER,
        "render-report": "1",
    }
    return options.base_url.rstrip("/") + "/?" + urlencode(query)


def rss_kib(pid: int | None) -> int | None:
    if not pid:
        return None
    out = subprocess.run(["ps", "-o", "rss=", "-p", str(pid)], capture_output=True, text=True).stdout
    return int(out.strip()) if out.strip() else None


def chrome_rss() -> dict:
    out = subprocess.run(["ps", "-axo", "pid=,rss=,command="], capture_output=True, text=True).stdout
    renderers, gpu = [], 0
    for line in out.splitlines():
        fields = line.strip().split(None, 2)
        if len(fields) != 3 or PROFILE_MARKER not in fields[2]:
            continue
        rss = int(fields[1])
        if "--type=renderer" in fields[2]:
            renderers.append(rss)
        elif "--type=gpu-process" in fields[2]:
            gpu += rss
    return {"largest_renderer_kib": max(renderers, default=0), "renderers_kib": sum(renderers), "gpu_kib": gpu}


class Soak:
    def __init__(self, options, browser: GameBrowser):
        self.options = options
        self.browser = browser
        self.actions: list = []
        self.started = time.monotonic()
        self.last_sample = -math.inf
        self.samples = options.out / "samples.jsonl"
        self.errors: list = []
        self.counts: dict[str, int] = {}
        self.kinds_seen: set[str] = set()
        self.chat_serial = 0

    # ── bookkeeping ──
    def elapsed(self) -> float:
        return time.monotonic() - self.started

    def count(self, key: str) -> None:
        self.counts[key] = self.counts.get(key, 0) + 1

    def sample(self, force: bool = False) -> None:
        if not force and self.elapsed() - self.last_sample < self.options.sample_seconds:
            return
        self.last_sample = self.elapsed()
        # Ask the probe for a fresh census; it is rebuilt on the next frame.
        try:
            self.browser.ev("window.xlqy_resource_probe&&window.xlqy_resource_probe(),true")
            time.sleep(0.3)
            page = self.browser.ev(PAGE_SAMPLE_JS)
        except Exception as error:  # noqa: BLE001 - a lost sample is recorded
            page = {"error": repr(error)[:400]}
        row = {
            "elapsed_s": round(self.elapsed(), 1),
            "server_rss_kib": rss_kib(self.options.server_pid),
            "chrome": chrome_rss(),
            "counts": dict(self.counts),
            "page": page,
        }
        with self.samples.open("a", encoding="utf-8") as handle:
            handle.write(json.dumps(row, ensure_ascii=False) + "\n")
        probe = (page.get("probe") or {}) if isinstance(page, dict) else {}
        latest = probe.get("latest") or {}
        print(
            f"[{row['elapsed_s']:7.0f}s] wasm={probe.get('wasm_memory_bytes', 0) / 2**20:.0f}MiB "
            f"heap={(page.get('js_heap_used') or 0) / 2**20:.0f}MiB ent={latest.get('entities')} "
            f"img={latest.get('images')} egui_tex={(latest.get('egui') or {}).get('textures')} "
            f"p95={page.get('frame_p95_ms')} renderer={row['chrome']['largest_renderer_kib'] // 1024}MiB "
            f"server={(row['server_rss_kib'] or 0) // 1024}MiB counts={self.counts}",
            flush=True,
        )

    def attempt(self, name: str, action) -> None:
        try:
            action()
            self.count(name)
        except Exception as error:  # noqa: BLE001 - the soak goes on
            self.count(name + "_failed")
            self.errors.append({"at_s": round(self.elapsed(), 1), "step": name, "error": repr(error)[:600]})
            print(f"  ! {name}: {repr(error)[:200]}", flush=True)
            self.recover()
        self.sample()

    def recover(self) -> None:
        """Close whatever a failed step left open and get back in game."""
        try:
            self.browser.activate()
            for _ in range(3):
                if self.browser.ev("JSON.parse(window.xlqy_ui_state()).open.length===0"):
                    break
                self.browser.pw("press", "Escape")
                time.sleep(0.3)
            if self.browser.ev("JSON.parse(window.xlqy_session_state()).screen") != "Game":
                self.wait_game(timeout=90)
        except Exception as error:  # noqa: BLE001
            self.errors.append({"at_s": round(self.elapsed(), 1), "step": "recover", "error": repr(error)[:400]})

    # ── game helpers ──
    def view(self) -> dict:
        return self.browser.ev(R)

    def wait_game(self, timeout: float = 120) -> None:
        self.browser.pw(
            "wait-until",
            "(()=>{try{const s=JSON.parse(window.xlqy_session_state()),r=" + R
            + ";return s.screen==='Game'&&r.map.ready&&r.player.sprite_drawn;}catch(e){return false}})()",
            "--timeout", str(int(timeout * 1000)),
        )

    def map_name(self) -> str:
        return self.browser.ev(R + ".map.name")

    def cmd(self, text: str) -> None:
        self.browser.ev("window.xlqy_cmd(" + json.dumps(text, ensure_ascii=False) + "),true")

    def walk_to(self, point, budget: float, until_map: str | None = None) -> bool:
        self.cmd(f"walk {point[0]} {point[1]}")
        started = time.monotonic()
        last_cmd = started
        while time.monotonic() - started < budget:
            time.sleep(1.0)
            view = self.view()
            if until_map and view["map"]["name"] == until_map and view["map"]["ready"]:
                return True
            px, py = view["player"]["predicted"]
            if not until_map and abs(px - point[0]) + abs(py - point[1]) < 96:
                return True
            if time.monotonic() - last_cmd > 8 and not view["player"].get("moving", True):
                self.cmd(f"walk {point[0]} {point[1]}")
                last_cmd = time.monotonic()
            self.sample()
        return False

    # ── activities ──
    def system_settings(self, cycle: int) -> None:
        scale = (80, 120, 100)[cycle % 3]
        zoom = (70, 100, 50, 80)[cycle % 4]
        self.browser.activate()
        self.browser.pw("press", "Alt+o")
        self.browser.wait(R + ".ui_trace.nodes.some(n=>n.id==='system.ui-scale." + str(scale) + "')")
        ER.pointer(self.browser, f"system.ui-scale.{scale}", self.actions)
        self.browser.wait(f"Math.abs({R}.camera.ui_scale-{scale / 100})<1e-3")
        ER.pointer(self.browser, f"system.zoom.{zoom}", self.actions)
        self.browser.wait(f"Math.abs({R}.camera.world_zoom-{zoom / 100})<1e-3")
        ER.pointer(self.browser, "window.System.close", self.actions)
        self.browser.wait("!JSON.parse(window.xlqy_ui_state()).open.includes('System')")

    def windows(self) -> None:
        US.toggle_bag(self.browser, self.actions)
        US.activity_hub(self.browser, self.actions)
        for window in WINDOWS:
            self.browser.ev(f"window.xlqy_ui('open:{window}'),true")
            time.sleep(0.4)
            self.browser.ev(f"window.xlqy_ui('close:{window}'),true")
        self.browser.wait("JSON.parse(window.xlqy_ui_state()).open.length===0")

    def inlay(self) -> None:
        view = self.view()
        first = not any(i.get("name") == US.BLADE for i in view["inventory_state"].get("craft", []))
        US.inlay(self.browser, self.options.out, self.actions, {"actions": self.actions, "checkpoints": []}, first)

    def recycle(self) -> None:
        ER.open_window(self.browser, "Inventory", "hud.action.inventory", self.actions)
        ER.pointer(self.browser, "inventory.recycle", self.actions)
        ER.wait_node(self.browser, "recycle.decompose")
        ER.pointer(self.browser, "recycle.close", self.actions)
        self.browser.wait(R + ".ui_trace.nodes.every(n=>n.id!=='equipment-recycle')")
        ER.pointer(self.browser, "hud.action.inventory", self.actions)
        self.browser.wait("!JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")

    def chat(self) -> None:
        self.chat_serial += 1
        text = f"soak line {self.chat_serial} {random.randint(1000, 9999)}"
        sent = US.chat(self.browser, self.actions, text)
        if not sent["sent"]:
            raise AssertionError({"chat_not_echoed": sent["chat_tail"]})

    def field(self, seconds: float) -> None:
        """Fight, pick up and gather on the current map."""
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            view = self.view()
            px, py = view["player"]["predicted"]
            for entity in view["entities"]:
                self.kinds_seen.add(entity["kind"])

            def near(e):
                return abs(e["world_x"] - px) + abs(e["world_y"] - py)

            candidates = [
                e for e in view["entities"]
                if e["kind"] in ("enemy", "floor_item", "item", "mine", "resource", "gather")
                and (e.get("hp", 1) > 0 or e["kind"] != "enemy")
                and near(e) < 900
            ]
            if candidates:
                target = min(candidates, key=near)
                self.cmd(f"clickid {target['id']}")
                self.count("field_" + target["kind"])
                time.sleep(2.5)
            else:
                angle = random.random() * math.tau
                self.cmd(f"walk {int(px + 400 * math.cos(angle))} {int(py + 300 * math.sin(angle))}")
                self.count("field_roam")
                time.sleep(3.0)
            self.sample()

    def trip(self, cycle: int) -> None:
        destination, exit_at, return_at = TRIPS[cycle % len(TRIPS)]
        if self.map_name() != CITY:
            raise AssertionError({"not_in_city": self.map_name()})
        if not self.walk_to(exit_at, 150, until_map=destination):
            raise AssertionError({"portal_not_reached": destination, "player": self.view()["player"]})
        self.count("map_change")
        self.wait_game()
        self.field(self.options.field_seconds)
        if not self.walk_to(return_at, 150, until_map=CITY):
            raise AssertionError({"return_not_reached": destination, "player": self.view()["player"]})
        self.count("map_change")
        self.wait_game()

    def relog(self) -> None:
        self.browser.activate()
        self.browser.pw("press", "Escape")
        time.sleep(0.5)
        self.browser.click("hud.exit.quit")
        self.browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Login'")
        self.browser.click("session.login.clear")
        for identifier, value in (("account", ACCOUNT), ("password", PASSWORD)):
            self.browser.click("session.login." + identifier)
            for character in value:
                self.browser.pw("press", character)
        self.browser.click("session.login.submit")
        self.browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
        self.browser.click("session.character-select.enter")
        self.wait_game()

    def reconnect(self) -> None:
        closed = self.browser.ev(
            "(()=>{const s=window.__soak.sockets.filter(s=>s.readyState===1);s.forEach(s=>s.close());return s.length;})()"
        )
        if not closed:
            raise AssertionError("no instrumented open socket yet (needs a relog first)")
        time.sleep(3)
        self.wait_game(timeout=90)

    def home(self) -> None:
        """Back to 杭州城 if a failed trip left the character elsewhere."""
        name = self.map_name()
        for destination, _, return_at in TRIPS:
            if name == destination:
                self.walk_to(return_at, 150, until_map=CITY)
                self.wait_game()

    def run(self) -> dict:
        b = self.browser
        b.pw("open", page_url(self.options))
        self.wait_game(timeout=180)
        b.activate()
        b.ev(INSTRUMENT_JS)
        self.sample(force=True)
        cycle = 0
        while self.elapsed() < self.options.minutes * 60:
            print(f"== cycle {cycle} at {self.elapsed():.0f}s", flush=True)
            self.attempt("home", self.home)
            self.attempt("system_settings", lambda: self.system_settings(cycle))
            self.attempt("windows", self.windows)
            self.attempt("inlay", self.inlay)
            self.attempt("recycle", self.recycle)
            self.attempt("chat", self.chat)
            self.attempt("trip", lambda: self.trip(cycle))
            if cycle % self.options.relog_every == self.options.relog_every - 1:
                self.attempt("relog", self.relog)
            if cycle % self.options.reconnect_every == self.options.reconnect_every - 1:
                self.attempt("reconnect", self.reconnect)
            cycle += 1
        self.sample(force=True)
        return {"cycles": cycle, "counts": self.counts, "errors": self.errors,
                "entity_kinds_seen": sorted(self.kinds_seen)}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--minutes", type=float, default=45)
    parser.add_argument("--sample-seconds", type=float, default=60)
    parser.add_argument("--field-seconds", type=float, default=90)
    parser.add_argument("--relog-every", type=int, default=3)
    parser.add_argument("--reconnect-every", type=int, default=2)
    parser.add_argument("--server-pid", type=int)
    parser.add_argument("--seed", type=int, default=261126)
    options = parser.parse_args()
    random.seed(options.seed)
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    options.out.mkdir(parents=True, exist_ok=True)
    options.work_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    US.ER.CHARACTER = CHARACTER
    US.ER.ENHANCE_ITEM = US.BLADE
    browser = GameBrowser(options.work_dir)
    soak = Soak(options, browser)
    report: dict = {"scenario": "long-play-soak", "status": "running", "url": page_url(options)}
    try:
        report.update(soak.run())
        report["status"] = "finished"
    except Exception as error:  # noqa: BLE001 - recorded, then re-raised
        report.update(status="aborted", error=repr(error), traceback=traceback.format_exc())
        raise
    finally:
        report.setdefault("errors", soak.errors)
        dump(options.out / "report.json", report)
        try:
            browser.pw("close")
        except Exception:  # noqa: BLE001 - best effort
            pass
    print(json.dumps({"status": report["status"], "cycles": report.get("cycles"),
                      "counts": report.get("counts"), "errors": len(report.get("errors", []))},
                     ensure_ascii=False))


if __name__ == "__main__":
    main()
