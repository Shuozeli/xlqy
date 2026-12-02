"""Real-key/pointer mount state E2E on an isolated declarative account."""

import argparse
import json
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def prepare_output(report: Path) -> Path:
    """Reserve report/screenshot paths before the browser can emit evidence."""
    assert not report.exists(), "preserve prior evidence"
    screenshot = report.with_suffix(".png")
    assert not screenshot.exists(), "preserve prior screenshot evidence"
    report.parent.mkdir(parents=True, exist_ok=True)
    return screenshot


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--url", required=True)
    parser.add_argument("--account", required=True)
    parser.add_argument("--character", required=True)
    parser.add_argument("--mount", default="云晶雀")
    parser.add_argument("--bag-slot", type=int, default=12)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    screenshot = prepare_output(options.out)
    options.work_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)

    browser = GameBrowser(options.work_dir)
    report = {
        "status": "running",
        "scenario": "equipped-mount-toggle-reload-reequip-toggle",
        "steps": [],
    }
    try:
        browser.pw("open", options.url)

        # Arrange: exact declarative account, actor render gate, equipped mount.
        browser.wait(
            "(() => {const s=JSON.parse(window.xlqy_session_state());"
            "const r=JSON.parse(window.xlqy_render());"
            f"return s.screen==='Game'&&s.account==={json.dumps(options.account)}"
            f"&&r.hud?.name==={json.dumps(options.character)};}})()"
        )
        browser.ready()
        browser.wait(
            "JSON.parse(window.xlqy_render()).inventory_state.equip"
            f".some(i=>i.index===8&&i.name==={json.dumps(options.mount)})"
        )
        if browser.ev("JSON.parse(window.xlqy_ui_state()).mounted"):
            browser.pw("press", "Q")
            browser.wait("!JSON.parse(window.xlqy_ui_state()).mounted")
        browser.wait("JSON.parse(window.xlqy_render()).player.action==='站立'")
        report["steps"].append({"unmounted": browser.record()})

        # Act: source Q hotkey mounts the currently equipped source item.
        browser.ev("new Promise(r=>setTimeout(()=>r(true),1100))")
        browser.pw("press", "Q")

        # Assert: authority, HUD label, composite frame and mount asset agree.
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());"
            "return r.character_state?.mounted===true"
            "&&r.player.mount_sprite_drawn===true&&r.player.action==='骑站';})()"
        )
        mounted = browser.record()
        assert mounted["ui"]["mounted"] is True
        assert mounted["labels"][0][0]["value"] == "乘骑"
        assert "/mount/" in mounted["player"]["frame_url"]
        report["steps"].append({"mounted": mounted})

        # Arrange the historical failure mode: remove the mount, reload a
        # genuinely unmounted session, then equip the item again through UI.
        browser.ev("new Promise(r=>setTimeout(()=>r(true),1100))")
        browser.pw("press", "Q")
        browser.wait("!JSON.parse(window.xlqy_ui_state()).mounted")
        if "Inventory" not in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
            browser.pw("press", "E")
        browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
        browser.click("inventory.equip.8")
        browser.wait("JSON.parse(window.xlqy_ui_state()).carried!==null")
        browser.click(f"inventory.bag.{options.bag_slot}")
        browser.wait(
            "!JSON.parse(window.xlqy_render()).inventory_state.equip"
            ".some(i=>i.index===8)"
        )

        browser.pw("reload")
        browser.wait(
            "(() => {const s=JSON.parse(window.xlqy_session_state());"
            "const r=JSON.parse(window.xlqy_render());"
            f"return s.screen==='Game'&&s.account==={json.dumps(options.account)}"
            f"&&r.hud?.name==={json.dumps(options.character)}"
            "&&r.player?.sprite_drawn===true&&r.character_state?.mounted===false;})()"
        )
        if "Inventory" not in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
            browser.pw("press", "E")
        browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
        bag = browser.ev("JSON.parse(window.xlqy_render()).inventory_state.bag")
        # Source Unequip ignores the clicked destination and inserts into the
        # first free bag slot. Resolve the authoritative restored slot rather
        # than pretending the visual destination controls that source rule.
        mount = next(entry for entry in bag if entry["name"] == options.mount)

        # Act: equip after login without a mount descriptor, close inventory,
        # then use the real Q hotkey again.
        browser.click(f"inventory.bag.{mount['index']}")
        browser.wait("JSON.parse(window.xlqy_ui_state()).carried!==null")
        browser.click("inventory.equip.8")
        browser.wait(
            "JSON.parse(window.xlqy_render()).inventory_state.equip"
            f".some(i=>i.index===8&&i.name==={json.dumps(options.mount)})"
        )
        browser.pw("press", "E")
        browser.ev("new Promise(r=>setTimeout(()=>r(true),1100))")
        browser.pw("press", "Q")

        # Assert: a freshly introduced mount renders and updates UI without a
        # second login or stale client descriptor.
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());"
            "return r.character_state?.mounted===true"
            "&&r.player.mount_sprite_drawn===true&&r.player.action==='骑站';})()"
        )
        reequipped = browser.record()
        assert reequipped["ui"]["mounted"] is True
        assert reequipped["labels"][0][0]["value"] == "乘骑"
        assert "/mount/" in reequipped["player"]["frame_url"]
        report["steps"].append({"reloaded_reequipped_and_mounted": reequipped, "item": mount})
        browser.pw("screenshot", "--filename", str(screenshot))
        report.update(status="passed", screenshot=str(screenshot))
    except Exception as error:
        report.update(status="failed", error=str(error))
        try:
            report["failure"] = browser.record()
        except Exception:
            pass
        raise
    finally:
        options.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        try:
            browser.pw("close")
        except Exception:
            pass
        print(json.dumps({"status": report["status"], "steps": len(report["steps"])}, ensure_ascii=False))


if __name__ == "__main__":
    main()
