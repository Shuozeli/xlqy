"""Real-Chrome proof of the source Assistant exchange/RunCheck relationship.

Use the isolated assistant/exchange-browser test world with its controlled
clock. All state changes below come from real source UI pointer events and
typed server messages; the clock is paused so exchange cannot exhaust an item
before the checkbox transition is observed.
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
from urllib.error import HTTPError
from urllib.parse import parse_qs, parse_qsl, urlencode, urlsplit, urlunsplit
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

# The original C++ client source is not part of this repository; point
# XLQY_ORIGINAL_SOURCE at a local checkout to run the source gates.
ORIGINAL_SOURCE_ROOT = Path(
    os.environ.get("XLQY_ORIGINAL_SOURCE", "/path/to/original-source")
)


def load_contract():
    path = Path(__file__).with_name("assistant-exchange-checkbox-contract.py")
    spec = importlib.util.spec_from_file_location("assistant_exchange_checkbox_contract", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


CONTRACT = load_contract()
assess_assistant_edge = CONTRACT.assess_assistant_edge
assess_render = CONTRACT.assess_render
assess_transition = CONTRACT.assess_transition
assess_transport = CONTRACT.assess_transport


ROOT = Path(__file__).resolve().parents[2]
WORLD = ROOT / "server/crates/test-world/tests/fixtures/assistant-exchange.world.json"
SOURCE = ORIGINAL_SOURCE_ROOT
ACCOUNT = "exchange-browser-account"
IDLE_ORIGIN = "兑换助手停止"
NORMAL_ORIGIN = "兑换助手甲"
R = "JSON.parse(window.xlqy_render())"


def fixture_identity() -> dict:
    raw = WORLD.read_bytes()
    world = json.loads(raw)
    assert world["format"] == "xlqy-test-world"
    assert world["id"] == "assistant/exchange-browser"
    assert world["clock"]["kind"] == "controlled"
    account = next(row for row in world["accounts"] if row["id"] == ACCOUNT)
    chars = {row["name"]: row for row in account["characters"]}
    assert chars[IDLE_ORIGIN]["location"] == {
        "map": "杭州城", "x": 16256, "y": 9088,
    }
    assert chars[IDLE_ORIGIN]["bag"] == [
        {"slot": 0, "item": "魔魄", "quantity": 1}
    ]
    assert chars[NORMAL_ORIGIN]["location"] == {
        "map": "杭州城", "x": 16768, "y": 9088,
    }
    assert chars[NORMAL_ORIGIN]["bag"] == [
        {"slot": 0, "item": "魔魄", "quantity": 2}
    ]
    return {"id": world["id"], "sha256": hashlib.sha256(raw).hexdigest(),
            "characters": [IDLE_ORIGIN, NORMAL_ORIGIN]}


def source_identity() -> dict:
    cpp = SOURCE / "GameClient/Src/Assistant.cpp"
    dfm = SOURCE / "GameClient/Src/Assistant.dfm"
    source = cpp.read_text(encoding="latin-1")
    form = dfm.read_text(encoding="latin-1")
    for method, required in (
        ("Button5Click", ("m_Running = true;", "m_State = emSwapItem;")),
        ("Button6Click", ("m_Running = false;", "m_State = emNormal;")),
        ("RunCheckClick", ("Run();",)),
        ("Run()", ("if (RunCheck->Checked)", "m_State = emNormal;")),
    ):
        marker = ("void TAutoForm::Run()" if method == "Run()" else
                  f"void __fastcall TAutoForm::{method}(TObject *Sender)")
        start = source.find(marker)
        assert start >= 0, f"original {method} missing"
        end = source.find("//---------------------------------------------------------------------------", start)
        block = source[start:end if end >= 0 else None]
        assert all(text in block for text in required), f"original {method} changed"
        if method in ("Button5Click", "Button6Click"):
            assert "RunCheck" not in block, f"original {method} touches RunCheck"
    assert "object RunCheck: TCheckBox" in form
    assert "OnClick = RunCheckClick" in form
    return {"assistant_cpp_sha256": hashlib.sha256(cpp.read_bytes()).hexdigest(),
            "assistant_dfm_sha256": hashlib.sha256(dfm.read_bytes()).hexdigest()}


def validate_urls(url: str, backend: str, asset_base: str) -> None:
    game = urlsplit(url)
    server = urlsplit(backend)
    assets = urlsplit(asset_base)
    for name, parsed in (("game", game), ("backend", server), ("asset-base", assets)):
        assert parsed.scheme in ("http", "https") and parsed.hostname, f"invalid {name} URL"
        assert parsed.hostname.endswith(".ts.net"), f"{name} needs full Tailscale MagicDNS"
        assert not parsed.username and not parsed.password, f"{name} URL contains credentials"
    assert not assets.query and not assets.fragment, "asset-base must be a static route URL"
    assert server.path in ("", "/") and not server.query and not server.fragment, \
        "backend URL must be an origin"
    query = parse_qs(game.query, strict_parsing=True)
    for key, expected in (("account", ACCOUNT), ("char", IDLE_ORIGIN),
                          ("debug-simulation", "1")):
        assert query.get(key) == [expected], f"invalid {key} route field"
    assert len(query.get("password", [])) == 1 and query["password"][0], \
        "missing seed credential"
    assert query.get("asset-base") == [asset_base.rstrip("/")], "wrong asset-base"
    assert query.get("server-http-base") == [backend.rstrip("/")], \
        "wrong server-http-base"
    ws = urlsplit(query.get("ws-url", [""])[0])
    assert ws.scheme == ("wss" if server.scheme == "https" else "ws")
    assert ws.netloc == server.netloc and ws.path == "/ws", "wrong WebSocket route"


def url_for_character(url: str, character: str) -> str:
    parsed = urlsplit(url)
    query = parse_qsl(parsed.query, keep_blank_values=True)
    assert sum(key == "char" for key, _ in query) == 1, "ambiguous character URL"
    updated = [(key, character if key == "char" else value) for key, value in query]
    return urlunsplit((parsed.scheme, parsed.netloc, parsed.path, urlencode(updated), parsed.fragment))


def post_clock(backend: str, command: str) -> None:
    assert command in ("pause", "resume")
    with urlopen(Request(backend.rstrip("/") + "/debug/simulation/" + command,
                         method="POST"), timeout=30) as response:
        assert response.status == 204 and response.read() == b"", "clock control failed"


def paused_phase(backend: str, character: str) -> int:
    url = backend.rstrip("/") + "/debug/simulation/phase?" + urlencode({"runner": character})
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        try:
            with urlopen(Request(url), timeout=10) as response:
                assert response.status == 204 and response.read() == b"", "phase read failed"
                assert response.headers["x-xlqy-debug-phase-paused"] == "1", \
                    "server clock resumed"
                return int(response.headers["x-xlqy-debug-phase-sim-ms"])
        except HTTPError as error:
            if error.code != 409:
                raise
            time.sleep(0.025)
    raise AssertionError("server phase was unavailable while paused")


def wait_game(browser: GameBrowser, character: str) -> None:
    expression = (
        "(()=>{const r=" + R + ";return window.xlqy_ready===true"
        "&&document.visibilityState==='visible'"
        "&&JSON.parse(window.xlqy_session_state()).screen==='Game'"
        "&&r.hud?.name===" + json.dumps(character, ensure_ascii=False)
        + "&&r.frame_rendered===true&&r.map?.ready===true"
        "&&r.map?.background?.failed===0"
        "&&r.map?.background?.loaded===r.map?.background?.expected"
        "&&r.map?.textures?.failed===0&&r.player?.sprite_drawn===true"
        "&&r.actor_sprites?.failed===0&&r.actor_sprites?.loaded===r.actor_count"
        "&&r.assistant_status_ui?.synchronized===true"
        "&&r.assistant_config_ui?.initialized===true"
        "&&r.assistant_status_ui?.started_at_server_ms!==null;})()"
    )
    browser.pw("wait-until", expression, "--timeout", "180000")
    browser.ready()
    browser.activate()


def open_basic(browser: GameBrowser) -> None:
    state = browser.ev("JSON.parse(window.xlqy_ui_state())")
    if "Assistant" not in state["open"]:
        browser.click("hud.assistant-toggle")
    browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')")
    browser.click("assistant.tab.基本设置")
    browser.wait("JSON.parse(window.xlqy_ui_state()).assistant.selected_tab==='基本设置'")


def select_demon_soul(browser: GameBrowser) -> None:
    browser.click("assistant.exchange.kind")
    browser.wait(R + ".semantic_ids.includes('assistant.exchange.kind.choice.1')")
    browser.click("assistant.exchange.kind.choice.1")


def checkpoint(browser: GameBrowser, character: str, phase: str, checked: bool) -> dict:
    browser.settle_paint()
    raw = browser.ev(R)
    return assess_render(raw, character, phase, checked)


def transport_baseline(browser: GameBrowser) -> tuple[int, int]:
    baseline = browser.ev("JSON.parse(window.xlqy_transport_history(0))")
    assert baseline.get("schema_version") == 1
    assert type(baseline.get("epoch")) is int and baseline["epoch"] > 0
    assert type(baseline.get("latest")) is int and baseline["latest"] >= 0
    # Startup can legitimately fill the 128-event ring; every read after this
    # cursor must be complete. The initial snapshot is already reflected in
    # the synchronized render above.
    return baseline["latest"], baseline["epoch"]


def click_edge(browser: GameBrowser, character: str, button: str, before: dict,
               expected_phase: str, expected_checked: bool, edge: str,
               cursor: int, epoch: int) -> tuple[dict, int, dict]:
    browser.click(button)
    semantic = "assistant.stop" if expected_checked else "assistant.start"
    browser.wait(
        "(()=>{const r=" + R + ";return r.assistant_status_ui?.phase==="
        + json.dumps(expected_phase)
        + "&&r.assistant_status_ui?.runtime_revision==="
        + str(before["runtime_revision"] + 1)
        + "&&r.semantic_ids.includes(" + json.dumps(semantic) + ");})()"
    )
    after = checkpoint(browser, character, expected_phase, expected_checked)
    transition = assess_transition(before, after, edge)
    batch = browser.ev(f"JSON.parse(window.xlqy_transport_history({cursor}))")
    next_cursor = assess_transport(batch, cursor, epoch)
    typed = assess_assistant_edge(batch["events"], after)
    return after, next_cursor, {"transition": transition, "typed": typed,
                                "status": after}


def redact(error: Exception, urls: tuple[str, ...]) -> str:
    message = repr(error)
    for url in urls:
        message = message.replace(url, "<seeded-game-url>")
    return message


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True, help="seeded idle-origin review URL")
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--asset-base", required=True, help="strict static asset route")
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    validate_urls(args.url, args.backend_url, args.asset_base)
    fixture = fixture_identity()
    source = source_identity()
    second_url = url_for_character(args.url, NORMAL_ORIGIN)
    work_dir, out = args.work_dir.resolve(), args.out.resolve()
    assert work_dir != out and not work_dir.exists() and not out.exists(), \
        "preserve task-specific Pwright state and prior evidence"
    work_dir.mkdir(parents=True)
    out.mkdir(parents=True)
    report: dict[str, object] = {
        "scenario": "source-exchange-runcheck-checkbox",
        "status": "running", "fixture": fixture, "source": source,
        "game_origin": urlunsplit((*urlsplit(args.url)[:2], "", "", "")),
        "backend_origin": args.backend_url.rstrip("/"),
        "asset_base": args.asset_base.rstrip("/"),
        "transitions": [], "screenshots": [],
        "started_at_continuity": {
            "browser_proved": False,
            "reason": "StateChanged has no start clock; only snapshot-derived values can be compared",
            "server_unit_contract": "server/crates/server/src/session/assistant_control/tests/live.rs",
        },
    }
    browser = GameBrowser(work_dir)
    opened = paused = False
    cleanup_errors: list[str] = []
    try:
        subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
        chrome = subprocess.run([E2E_CHROME, "status"], check=True,
                                capture_output=True, text=True)
        report["chrome"] = chrome.stdout.strip()
        browser.pw("open", args.url)
        opened = True
        wait_game(browser, IDLE_ORIGIN)
        report["websocket"] = browser.websocket_preflight()
        browser.ev("window.xlqy_time('advance',0);true")
        post_clock(args.backend_url, "pause")
        paused = True
        browser.ev("window.xlqy_time('pause',0);true")
        browser.wait(R + ".timeline.paused===true")
        initial_ms = paused_phase(args.backend_url, IDLE_ORIGIN)
        report["paused_sim_ms"] = initial_ms

        open_basic(browser)
        idle = checkpoint(browser, IDLE_ORIGIN, "idle", False)
        report["idle_origin_before"] = idle
        select_demon_soul(browser)
        cursor, epoch = transport_baseline(browser)
        exchange, cursor, row = click_edge(
            browser, IDLE_ORIGIN, "assistant.exchange.start", idle,
            "exchanging", False, "idle_exchange", cursor, epoch,
        )
        report["transitions"].append(row)
        shot = out / "idle-origin-exchange-unchecked.png"
        browser.pw("screenshot", "--filename", str(shot))
        report["screenshots"].append(shot.name)
        normal, cursor, row = click_edge(
            browser, IDLE_ORIGIN, "assistant.start", exchange,
            "searching", True, "exchange_to_normal", cursor, epoch,
        )
        report["transitions"].append(row)
        shot = out / "same-run-normal-checked.png"
        browser.pw("screenshot", "--filename", str(shot))
        report["screenshots"].append(shot.name)
        _, cursor, row = click_edge(
            browser, IDLE_ORIGIN, "assistant.stop", normal,
            "idle", False, "runcheck_stop", cursor, epoch,
        )
        report["transitions"].append(row)
        assert paused_phase(args.backend_url, IDLE_ORIGIN) == initial_ms, \
            "server clock advanced during idle-origin checkbox sequence"

        browser.pw("goto", second_url)
        wait_game(browser, NORMAL_ORIGIN)
        browser.ev("window.xlqy_time('pause',0);true")
        browser.wait(R + ".timeline.paused===true")
        assert paused_phase(args.backend_url, NORMAL_ORIGIN) == initial_ms, \
            "server clock advanced between source scenarios"
        open_basic(browser)
        idle = checkpoint(browser, NORMAL_ORIGIN, "idle", False)
        report["normal_origin_before"] = idle
        cursor, epoch = transport_baseline(browser)
        normal, cursor, row = click_edge(
            browser, NORMAL_ORIGIN, "assistant.start", idle,
            "searching", True, "normal_start", cursor, epoch,
        )
        report["transitions"].append(row)
        select_demon_soul(browser)
        exchange, cursor, row = click_edge(
            browser, NORMAL_ORIGIN, "assistant.exchange.start", normal,
            "exchanging", True, "normal_exchange", cursor, epoch,
        )
        report["transitions"].append(row)
        shot = out / "normal-origin-exchange-checked.png"
        browser.pw("screenshot", "--filename", str(shot))
        report["screenshots"].append(shot.name)
        _, cursor, row = click_edge(
            browser, NORMAL_ORIGIN, "assistant.stop", exchange,
            "idle", False, "exchange_runcheck_stop", cursor, epoch,
        )
        report["transitions"].append(row)
        shot = out / "runcheck-unchecked-stopped.png"
        browser.pw("screenshot", "--filename", str(shot))
        report["screenshots"].append(shot.name)
        assert paused_phase(args.backend_url, NORMAL_ORIGIN) == initial_ms, \
            "server clock advanced during normal-origin checkbox sequence"
        continuity_edges = {"exchange_to_normal", "normal_exchange"}
        report["started_at_continuity"]["browser_proved"] = all(
            row["transition"]["started_at_compared"]
            for row in report["transitions"]
            if row["transition"]["edge"] in continuity_edges
        )
        report["status"] = "passed"
    except Exception as error:
        safe = redact(error, (args.url, second_url))
        report.update(status="failed", error=safe)
        raise RuntimeError(safe) from None
    finally:
        if opened:
            try:
                browser.pw("close")
            except Exception as error:
                cleanup_errors.append(redact(error, (args.url, second_url)))
        if paused:
            try:
                post_clock(args.backend_url, "resume")
            except Exception as error:
                cleanup_errors.append(redact(error, (args.url, second_url)))
        if cleanup_errors:
            report["cleanup_errors"] = cleanup_errors
            report["status"] = "failed"
        (out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    assert not cleanup_errors, f"cleanup failed: {cleanup_errors}"


if __name__ == "__main__":
    main()
