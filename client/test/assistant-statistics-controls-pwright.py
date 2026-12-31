"""Exercise Assistant statistics import, refresh and clear in real Chrome."""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import subprocess
import uuid
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
S = R + ".assistant_status_ui"
A = R + ".assistant_server"
C = R + ".assistant_config_ui"


def load_support(filename: str, name: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


LIFECYCLE = load_support(
    "assistant-control-dismount-pwright.py", "assistant_control_support"
)
CONFIG_FILE = load_support("assistant-config-file-pwright.py", "assistant_config_file_support")
def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def render_gate(browser: GameBrowser) -> dict:
    gate = browser.ev(
        "(()=>{const r="
        + R
        + ";return {player:r.player.sprite_drawn,map:r.map.ready,"
        "map_failed:r.map.textures.failed,actors:r.actor_sprites};})()"
    )
    assert gate["player"] and gate["map"] and gate["map_failed"] == 0, gate
    assert gate["actors"]["failed"] == 0, gate
    return gate


def source_counters() -> dict:
    return {
        "running_ms": 12_000,
        "kills": 7,
        "experience": 800,
        "numen": 9,
        "pickup_attempts": 2,
        "gather_attempts": 3,
        "mining_attempts": 4,
        "skinning_attempts": 5,
        "named_items": [
            {"name": "并蒂莲", "amount": 3},
            {"name": "铁矿石", "amount": 4},
        ],
        "named_kills": [{"name": "山贼", "amount": 7}],
        "named_uses": [{"name": "试炼幻境卷轴", "amount": 2}],
    }


def counters(statistics: dict) -> dict:
    return {key: statistics[key] for key in source_counters()}


def cleared(statistics: dict) -> bool:
    return counters(statistics) == {
        "running_ms": 0,
        "kills": 0,
        "experience": 0,
        "numen": 0,
        "pickup_attempts": 0,
        "gather_attempts": 0,
        "mining_attempts": 0,
        "skinning_attempts": 0,
        "named_items": [],
        "named_kills": [],
        "named_uses": [],
    }


def assess(evidence: dict) -> dict[str, bool]:
    checks = {
        "real_file_import_seeded_authoritative_statistics": counters(
            evidence["imported"]
        )
        == source_counters(),
        "refresh_preserved_values_and_advanced_sequence": counters(
            evidence["refreshed"]
        )
        == source_counters()
        and evidence["refreshed"]["sequence"]
        > evidence["imported"]["sequence"],
        "clear_zeroed_all_source_counters": cleared(evidence["cleared"]),
        "clear_advanced_sequence": evidence["cleared"]["sequence"]
        > evidence["refreshed"]["sequence"],
        "clear_persisted_after_real_login": evidence["persisted"]
        == evidence["cleared"],
        # Since 90041dceb (CHAR-26) CheckBox39 自动保存助手统计记录 is an
        # ordinary enabled checkbox (Assistant.dfm:1805-1812) with no effect.
        "source_autosave_is_an_enabled_checkbox": evidence["autosave"]["interaction"]
        == "typed_input_event",
        "real_pointer_and_file_input_only": evidence["drivers"]
        and all(
            driver in {"real-pointer", "real-file-upload"}
            for driver in evidence["drivers"]
        ),
        "render_gates_healthy": all(
            gate["player"]
            and gate["map"]
            and gate["map_failed"] == 0
            and gate["actors"]["failed"] == 0
            for gate in evidence["render_gates"]
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def screenshot(browser: GameBrowser, path: Path) -> dict:
    browser.pw("screenshot", "--filename", str(path))
    return {"file": path.name, "sha256": sha256(path)}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "preserve prior Pwright state"
    assert not options.out.exists(), "preserve prior statistics-control evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    browser.url = options.url
    evidence: dict[str, object] = {
        "status": "running",
        "scenario": "source-assistant-statistics-refresh-clear-persist",
        "url": options.url,
        "chrome": chrome,
        "drivers": [],
        "render_gates": [],
        "screenshots": [],
    }
    opened = False
    try:
        # Arrange: import a source-shaped GB18030 file through the visible
        # button and a real browser file input. This gives refresh/clear a
        # non-zero authoritative value without mutating client state directly.
        account = "st" + uuid.uuid4().hex[:8]
        evidence["account"] = account
        LIFECYCLE.create_character(browser, account)
        opened = True
        evidence["render_gates"].append(render_gate(browser))
        LIFECYCLE.window(browser)
        browser.click("assistant.tab.基本设置")
        evidence["drivers"].extend(["real-pointer", "real-pointer"])

        import_path = options.out / "statistics.cfg"
        import_source = (
            "[基本设置]\r\n自动打怪=1\r\n"
            "[助手统计]\r\n运行时间=12\r\n获得经验=800\r\n获得元神=9\r\n"
            "杀怪数量=7\r\n拾取数量=2\r\n采集数量=3\r\n挖矿数量=4\r\n剥取数量=5\r\n"
            "[物品统计]\r\n并蒂莲=3\r\n铁矿石=4\r\n"
            "[杀怪统计]\r\n山贼=7\r\n"
            "[使用物品]\r\n试炼幻境卷轴=2\r\n"
        )
        import_path.write_bytes(import_source.encode("gb18030"))
        # Keep the product file input but suppress the native macOS picker,
        # which would block every later Pwright attach (as the config-file
        # harness does).
        CONFIG_FILE.install_import_picker_probe(browser)
        browser.click("assistant.settings.reload")
        evidence["drivers"].append("real-pointer")
        browser.wait("document.querySelector('[data-xlqy-assistant-config=import]')!==null")
        import_bytes = list(import_path.read_bytes())
        browser.ev(
            "(()=>{const input=document.querySelector('[data-xlqy-assistant-config=import]');"
            "if(!input)throw Error('missing assistant file input');"
            "const transfer=new DataTransfer();transfer.items.add(new File([new Uint8Array("
            + json.dumps(import_bytes)
            + ")],'statistics.cfg',{type:'text/plain'}));"
            "input.files=transfer.files;input.dispatchEvent(new Event('change',{bubbles:true}));"
            "return true;})()"
        )
        evidence["drivers"].append("real-file-upload")
        browser.wait(
            # Since 4a69d4619 the import saves at once, so its 已读取 feedback
            # is replaced by the save acknowledgement; wait for the settled
            # editor and the imported statistics instead.
            "document.querySelector('[data-xlqy-assistant-config=import]')===null&&!"
            + C
            + ".saving&&"
            + S
            + ".statistics.kills>0"
        )
        evidence["file_input_created"] = True
        evidence["imported"] = browser.ev(S + ".statistics")

        # Act: both source buttons must travel through the typed server command
        # path. Refresh republishes the same values with a later sequence
        # (opening a page may ask for one too); Clear waits for authority and
        # publishes the all-zero snapshot.
        browser.click("assistant.tab.助手统计")
        evidence["drivers"].append("real-pointer")
        # The page is drawn on the frame after the tab click.
        browser.wait(
            R + ".ui_trace.nodes.some(n=>n.id==='assistant.statistics.autosave'&&n.visible)"
        )
        evidence["autosave"] = browser.ev(
            "(()=>{const n="
            + R
            + ".ui_trace.nodes.find(n=>n.id==='assistant.statistics.autosave');"
            "if(!n)throw Error('missing autosave');return {interaction:n.interaction,paint:n.paint};})()"
        )
        evidence["screenshots"].append(
            screenshot(browser, options.out / "01-imported-statistics.png")
        )
        shown = browser.ev(S + ".statistics.sequence")
        browser.click("assistant.statistics.refresh")
        evidence["drivers"].append("real-pointer")
        browser.wait(S + f".statistics.sequence>{shown}&&" + A + ".statistics_pending===null")
        evidence["refreshed"] = browser.ev(S + ".statistics")

        browser.click("assistant.statistics.clear")
        evidence["drivers"].append("real-pointer")
        browser.wait(
            S
            + f".statistics.sequence>{evidence['refreshed']['sequence']}&&"
            + A
            + ".statistics_pending===null&&"
            + S
            + ".statistics.kills===0&&"
            + S
            + ".statistics.named_items.length===0&&"
            + S
            + ".statistics.named_kills.length===0&&"
            + S
            + ".statistics.named_uses.length===0"
        )
        evidence["cleared"] = browser.ev(S + ".statistics")
        evidence["screenshots"].append(
            screenshot(browser, options.out / "02-cleared-statistics.png")
        )

        # Assert: a real login reconstructs the cleared server-owned snapshot;
        # a client-only optimistic clear would restore the imported counters.
        browser.login(account)
        browser.wait(S + ".statistics.sequence>0")
        evidence["render_gates"].append(render_gate(browser))
        evidence["persisted"] = browser.ev(S + ".statistics")
        evidence["checks"] = assess(evidence)
        evidence["status"] = "passed"
    except Exception as error:
        evidence.update(status="failed", error=repr(error))
        try:
            evidence["failure_render"] = browser.ev(R)
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            evidence["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(evidence, ensure_ascii=False, indent=2) + "\n"
        )
        if opened:
            try:
                browser.pw("close")
            except Exception as close_error:  # noqa: BLE001
                evidence["close_error"] = repr(close_error)
        print(json.dumps({"status": evidence["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
