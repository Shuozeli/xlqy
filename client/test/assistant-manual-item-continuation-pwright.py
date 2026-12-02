"""Real Chrome proof that using a quick-bar item does not stop Assistant.

The isolated quickbar-consumable world has one owned 馒头 stack and a
controlled clock. A real bag-to-quick-bar pointer move and item click must
preserve the Assistant run through its next ordinary MainLoop callback.
"""

from __future__ import annotations

import os
import argparse
import hashlib
import importlib.util
import json
import subprocess
import time
from pathlib import Path
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

# The original C++ client source is not part of this repository; point
# XLQY_ORIGINAL_SOURCE at a local checkout to run the source gates.
ORIGINAL_SOURCE_ROOT = Path(
    os.environ.get("XLQY_ORIGINAL_SOURCE", "/path/to/original-source")
)

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ORIGINAL_SOURCE_ROOT
ACCOUNT = "quickbar-consumable-account"
CHARACTER = "快捷物品甲"
ITEM = "馒头"
R = "JSON.parse(window.xlqy_render())"
S = R + ".assistant_status_ui"
QUICK = "hud.quick-item.3"
QUICK_PAINT = (
    R + ".ui_trace.nodes.find(n=>n.id==='" + QUICK + "').paint"
    ".find(p=>p.kind==='item_slot')"
)


def sibling(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


MANUAL = sibling("assistant-manual-skill-continuation-pwright.py")
LIFECYCLE = MANUAL.LIFECYCLE
PHASE = MANUAL.PHASE


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def fixture_gate(declaration: Path, provenance: Path) -> dict:
    world = json.loads(declaration.read_text(encoding="utf-8"))
    receipt = json.loads(provenance.read_text(encoding="utf-8"))
    assert world["id"] == receipt["world_id"] == "inventory/quickbar-consumable"
    assert receipt["declaration_sha256"] == sha256(declaration)
    assert receipt["clock"] == world["clock"] == {
        "kind": "controlled", "unix_ms": 1790064000000,
    }
    assert receipt["storage_namespace"].startswith("xlqy3_test_world_")
    character = world["accounts"][0]["characters"][0]
    assert world["accounts"][0]["id"] == ACCOUNT
    assert character["name"] == CHARACTER
    assert character["bag"] == [{"slot": 0, "item": ITEM, "quantity": 3}]
    return {"world_id": world["id"], "sha256": sha256(declaration),
            "namespace": receipt["storage_namespace"]}


def source_gate() -> dict:
    assistant = SOURCE / "GameClient/Src/Assistant.cpp"
    equip = SOURCE / "GameClient/Src/Equip.cpp"
    text = assistant.read_text(encoding="latin-1")
    assert "void TAutoForm::MainLoop" in text and "if (!m_Running)" in text
    assert "void __fastcall TAutoForm::Button6Click" in text
    item_source = equip.read_text(encoding="latin-1")
    marker = "void KmEquip::UseItem(KmItem* Item)"
    assert marker in item_source
    item_block = item_source.split(marker, 1)[1].split(
        "//---------------------------------------------------------------------------", 1
    )[0]
    assert "GpSpc->UseFood(Item);" in item_block
    assert "SendUseItem(Item, 1);" in item_block
    assert "m_Running" not in item_block and "RunCheck" not in item_block
    return {"assistant_cpp_sha256": sha256(assistant),
            "equip_cpp_sha256": sha256(equip)}


def next_natural_mainloop(browser: GameBrowser, backend: str) -> dict:
    before = PHASE.scheduler_phase(backend, CHARACTER)
    assert before["paused"] == 1
    current = before
    seconds = browser.ev(R + ".timeline.seconds")
    for frames in range(1, 31):
        target = current["sim_ms"] + 40
        with urlopen(Request(backend.rstrip("/") + "/debug/simulation/advance/40",
                             method="POST"), timeout=30) as response:
            assert response.status == 204 and not response.read()
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            current = PHASE.scheduler_phase(backend, CHARACTER)
            assert current["sim_ms"] == target, "clock changed outside this replay"
            if (current["world_next_frame_due_ms"] > target
                    and current["next_assistant_poll_due_ms"] > target):
                break
            time.sleep(0.01)
        else:
            raise AssertionError("ordinary world frame did not settle")
        if current["mainloop_counter"] > before["mainloop_counter"]:
            break
    else:
        raise AssertionError("no natural MainLoop callback within 30 frames")
    assert current["mainloop_counter"] == before["mainloop_counter"] + 1
    browser.activate()
    browser.ev(f"window.xlqy_time('advance',{frames * 40});true")
    browser.wait(f"Math.abs({R}.timeline.seconds-{seconds + frames * 0.04})<0.0005")
    return {"before": before, "after": current, "frames": frames}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--expected-wasm-sha256", required=True)
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--fixture-provenance", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    assert not args.work_dir.exists() and not args.out.exists(), "preserve prior evidence"
    fixture = fixture_gate(args.fixture, args.fixture_provenance)
    source = source_gate()
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    browser = GameBrowser(args.work_dir.resolve())
    browser.url = MANUAL.RIGHT.scenario_url(
        args.url, account=ACCOUNT, password="dev", character=CHARACTER,
        ws_url=args.ws_url, server_http_base=args.backend_url,
    )
    report = {"status": "running", "scenario": "manual-item-preserves-assistant",
              "source": source, "fixture": fixture, "screenshots": []}
    opened = started = False
    try:
        opened = True
        LIFECYCLE.open_existing_character(browser, ACCOUNT, CHARACTER)
        report["wasm"] = MANUAL.wasm_gate(browser, args.expected_wasm_sha256)
        browser.ev("window.xlqy_time('pause',0);true")
        browser.wait(R + ".timeline.paused===true")
        assert PHASE.scheduler_phase(args.backend_url, CHARACTER)["paused"] == 1
        report["config"] = LIFECYCLE.set_isolated_config(
            browser, combat=False, auto_mount=False
        )
        LIFECYCLE.window(browser)
        browser.click("assistant.start")
        browser.wait(S + ".running===true")
        started = True
        LIFECYCLE.window(browser, False)
        before = browser.ev(S)
        report["before"] = before
        browser.pw("press", "E")
        browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
        bag = browser.ev(R + ".inventory_state.bag")
        assert any(row["index"] == 0 and row["name"] == ITEM
                   and row["quantity"] == 3 for row in bag)
        browser.click("inventory.bag.0")
        browser.wait("JSON.parse(window.xlqy_ui_state()).carried!==null")
        browser.click(QUICK)
        browser.wait(QUICK_PAINT + ".item_id==='馒头'&&" + QUICK_PAINT + ".quantity===3")
        assert browser.ev("JSON.parse(window.xlqy_ui_state()).carried") is None
        browser.pw("press", "E")
        browser.wait("!JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
        action_cursor = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
        transport_cursor = browser.ev("JSON.parse(window.xlqy_transport_history(0)).latest")
        browser.click(QUICK)
        browser.wait(
            "(()=>{const r=" + R + ";return " + QUICK_PAINT + ".quantity===2"
            "&&JSON.parse(window.xlqy_action_history(" + str(action_cursor) + "))"
            ".events.some(e=>e.kind==='item_use'&&e.result==='accepted'"
            "&&e.item_name==='馒头'&&e.quantity===1);})()"
        )
        after_use = browser.ev(S)
        assert MANUAL.running_same_run(before, after_use)
        report["after_use"] = after_use
        report["natural_callback"] = next_natural_mainloop(browser, args.backend_url)
        after_tick = browser.ev(S)
        assert MANUAL.running_same_run(before, after_tick)
        assert browser.ev(QUICK_PAINT + ".quantity") == 2
        transport = browser.ev(
            f"JSON.parse(window.xlqy_transport_history({transport_cursor}))"
        )
        assert transport["gap"] is False
        assert not any(row.get("reason") == "manual_override"
                       for row in transport["events"])
        render = browser.ev(R)
        assert render["map"]["ready"] is True
        assert render["player"]["sprite_drawn"] is True
        assert render["actor_sprites"]["failed"] == 0
        report.update(status="passed", after_tick=after_tick,
                      action=browser.ev(
                          f"JSON.parse(window.xlqy_action_history({action_cursor})).events"
                      ), transport=transport)
        shot = args.out / "manual-item-assistant-continues.png"
        browser.pw("screenshot", "--filename", str(shot))
        report["screenshots"].append({"path": shot.name, "sha256": sha256(shot)})
    except Exception as error:  # noqa: BLE001 - report any browser/test failure
        report.update(status="failed", error=type(error).__name__)
        raise AssertionError(type(error).__name__) from None
    finally:
        if opened and started:
            try:
                LIFECYCLE.window(browser)
                browser.click("assistant.stop")
                browser.wait(S + ".running===false")
            except Exception as error:  # noqa: BLE001 - record cleanup failure
                report.update(status="failed", cleanup_error=type(error).__name__)
        if opened:
            try:
                browser.pw("close")
            except Exception as error:  # noqa: BLE001 - record tab-close failure
                report.update(status="failed", close_error=type(error).__name__)
        (args.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        if report.get("cleanup_error") or report.get("close_error"):
            raise AssertionError("Assistant item replay cleanup failed")


if __name__ == "__main__":
    main()
