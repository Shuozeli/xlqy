"""Capture cold NPC Bevy load states and completed Chrome resource timings.

This intentionally preserves the existing fail-closed `GameBrowser.ready()`
gate. A timed-out gate is evidence, not a reason to continue a gameplay E2E.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import time
import uuid
from pathlib import Path

from gameplay_browser import GameBrowser


def sidecar(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


DIAGNOSTIC = r"""(()=>{
  const r=JSON.parse(window.xlqy_render());
  const entries=performance.getEntriesByType('resource');
  const sprite=entries.filter(e=>e.name.includes('/sprite/'));
  const sheet=entries.filter(e=>e.name.includes('/sheet/'));
  const npc=r.entities.filter(e=>e.kind==='npc');
  const guide=npc.find(e=>e.name==='新手指导员');
  const summary=list=>({count:list.length,
    first:list.slice(0,3).map(e=>({name:e.name,status:e.responseStatus,
      duration:Math.round(e.duration),transfer:e.transferSize})),
    max_duration_ms:Math.round(Math.max(0,...list.map(e=>e.duration)))});
  return {time:performance.now(),visibility:document.visibilityState,
    has_focus:document.hasFocus(),actors:r.actor_sprites,actor_count:r.actor_count,
    npc_count:npc.length,npc_loaded:npc.filter(e=>e.rendered_as==='sprite').length,
    npc_loading:npc.filter(e=>e.rendered_as!=='sprite').map(e=>({
      name:e.name,requested:e.render_intent?.requested_url,
      texture:e.texture_url})),guide,resources:{sprite:summary(sprite),
    sheet:summary(sheet),all:entries.length,
    timing_buffer_may_be_full:entries.length>=250}};
})()"""


def login_existing(browser: GameBrowser, account: str, character: str) -> None:
    browser.pw("reload")
    browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
    browser.pw("press", "Shift")
    browser.websocket_preflight()
    browser.click("session.login.clear")
    for field, value in (("account", account), ("password", "play")):
        browser.click("session.login." + field)
        for letter in value:
            browser.pw("press", letter)
    browser.click("session.login.submit")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.enter")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()
    assert browser.ev("JSON.parse(window.xlqy_render()).hud.name") == character


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--expected-route", required=True)
    parser.add_argument("--server-pid", required=True, type=int)
    parser.add_argument("--server-binary", required=True, type=Path)
    parser.add_argument("--expected-server-sha256", required=True)
    parser.add_argument("--storage-namespace", required=True)
    parser.add_argument("--existing-account")
    parser.add_argument("--expected-character")
    parser.add_argument("--work-dir", required=True, type=Path)
    args = parser.parse_args()
    assert not args.work_dir.exists(), "preserve task-specific Pwright state"
    assert bool(args.existing_account) == bool(args.expected_character)
    backend = sidecar("assistant-live-occupancy-pwright.py")
    backend.validate_isolated_backend(
        args.url, args.backend_url, args.expected_route, args.server_pid,
        args.server_binary.resolve(), args.expected_server_sha256,
        args.storage_namespace,
    )
    args.work_dir.mkdir(parents=True)
    browser = GameBrowser(args.work_dir)
    resources = sidecar("assistant-resources-pwright.py")
    browser.pw("open", args.url)
    browser.wait("window.xlqy_ready===true")
    account = args.existing_account or "ncl" + uuid.uuid4().hex[:12]
    print(json.dumps({"account": account, "url": args.url}, ensure_ascii=False), flush=True)
    try:
        try:
            if args.existing_account:
                login_existing(browser, account, args.expected_character)
            else:
                resources.create_character(browser, account)
        except RuntimeError as error:
            if "Timeout waiting for expression to be truthy" not in str(error):
                raise
            print(json.dumps({"gate_error": str(error)[:500]}, ensure_ascii=False),
                  flush=True)
        for sample in range(3):
            print(json.dumps({"sample": sample, "state": browser.ev(DIAGNOSTIC)},
                             ensure_ascii=False), flush=True)
            if sample < 2:
                time.sleep(5)
    finally:
        browser.pw("tab-close")


if __name__ == "__main__":
    main()
