"""Replay a complete source Assistant exchange arrival in dedicated Chrome.

The isolated test world supplies 兑换助手停止 outside the 魔魄 exchange rectangle.
This proof follows its typed motion plan and arrived receipt through the real
Assistant UI, then checks that the item is used only on a later MainLoop tick.
"""

from __future__ import annotations

import os
import argparse
import hashlib
import json
import subprocess
import time
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlencode, urlsplit
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


ROOT = Path(__file__).resolve().parents[2]
WORLD = ROOT / "server/crates/test-world/tests/fixtures/assistant-exchange.world.json"
CHARACTER = "兑换助手停止"
ACCOUNT = "exchange-browser-account"
ACTOR = f"entity/player/{CHARACTER}"
MAP = "杭州城"
ITEM = "魔魄"
START = [16_256, 9_088]
DESTINATION = [16_768, 9_088]
EXHAUSTED = "魔魄已经兑换完毕!"
REWARDS = ("exp", "numen", "gold", "fame")
R = "JSON.parse(window.xlqy_render())"
PHASE_PREFIX = "x-xlqy-debug-phase-"
PHASE_REQUIRED = (
    "sim-ms", "paused", "mainloop-initialized", "mainloop-counter",
    "next-assistant-poll-due-ms",
)
PHASE_OPTIONAL = (
    "mainloop-last-ms", "mainloop-next-due-ms", "last-assistant-poll-ms",
)


def fixture_identity() -> dict:
    """Reject a different seed before claiming this route's exact start."""
    raw = WORLD.read_bytes()
    world = json.loads(raw)
    assert world["format"] == "xlqy-test-world"
    assert world["id"] == "assistant/exchange-browser"
    assert world["clock"]["kind"] == "controlled"
    account = next(a for a in world["accounts"] if a["id"] == ACCOUNT)
    character = next(c for c in account["characters"] if c["name"] == CHARACTER)
    assert character["location"] == {"map": MAP, "x": START[0], "y": START[1]}
    assert character["bag"] == [{"slot": 0, "item": ITEM, "quantity": 1, "bound": True}]
    return {"world_id": world["id"], "declaration_sha256": hashlib.sha256(raw).hexdigest(),
            "character": CHARACTER, "start": START, "destination": DESTINATION}


def validate_url(url: str, backend: str) -> None:
    """Keep the incoming credential URL out of reports and error messages."""
    parsed = urlsplit(url)
    server = urlsplit(backend)
    assert parsed.scheme in ("http", "https") and parsed.netloc, "invalid review URL"
    assert server.scheme in ("http", "https") and server.netloc, "invalid backend URL"
    query = parse_qs(parsed.query, strict_parsing=True)
    for key, expected in (("account", ACCOUNT), ("char", CHARACTER),
                          ("debug-simulation", "1")):
        assert query.get(key) == [expected], f"invalid {key} route field"
    assert len(query.get("password", [])) == 1 and query["password"][0], "missing seed credential"
    assert query.get("asset-base") == [os.environ.get("XLQY_STATIC_ASSET_BASE", backend.rstrip("/")).rstrip("/")], "wrong asset base"
    assert query.get("server-http-base") == [backend.rstrip("/")], "wrong server base"
    ws = urlsplit(query.get("ws-url", [""])[0])
    assert ws.scheme == ("wss" if server.scheme == "https" else "ws"), "wrong WebSocket scheme"
    assert ws.netloc == server.netloc and ws.path == "/ws", "wrong WebSocket endpoint"


def post_clock(backend: str, command: str, milliseconds: int = 0) -> None:
    assert command in ("pause", "advance", "resume")
    assert command != "advance" or milliseconds > 0
    suffix = f"/{command}" + (f"/{milliseconds}" if command == "advance" else "")
    with urlopen(Request(backend.rstrip("/") + "/debug/simulation" + suffix,
                         method="POST"), timeout=30) as response:
        assert response.status == 204 and response.read() == b"", "clock control failed"


def read_phase(backend: str) -> dict[str, int]:
    """Read the real server scheduler; this debug endpoint does not run it."""
    url = backend.rstrip("/") + "/debug/simulation/phase?" + urlencode({"runner": CHARACTER})
    with urlopen(Request(url, method="GET"), timeout=10) as response:
        assert response.status == 204 and response.read() == b"", "phase read failed"
        phase = {}
        for name in PHASE_REQUIRED:
            phase[name.replace("-", "_")] = int(response.headers[PHASE_PREFIX + name])
        for name in PHASE_OPTIONAL:
            value = response.headers.get(PHASE_PREFIX + name)
            if value is not None:
                phase[name.replace("-", "_")] = int(value)
        return phase


def wait_phase(backend: str, *, expected_sim_ms: int | None = None,
               poll_complete: bool = False) -> dict[str, int]:
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        try:
            phase = read_phase(backend)
        except HTTPError as error:
            if error.code != 409:
                raise
            time.sleep(0.025)
            continue
        if expected_sim_ms is not None:
            assert phase["sim_ms"] == expected_sim_ms, "server clock changed unexpectedly"
        if (poll_complete and (phase.get("last_assistant_poll_ms") != phase["sim_ms"]
                               or phase["next_assistant_poll_due_ms"] <= phase["sim_ms"])):
            time.sleep(0.025)
            continue
        return phase
    raise AssertionError("server scheduler did not acknowledge the controlled tick")


def check_phase_step(before: dict, after: dict, milliseconds: int) -> None:
    assert before["paused"] == after["paused"] == 1, "clock resumed during replay"
    assert after["sim_ms"] == before["sim_ms"] + milliseconds, "server clock delta changed"
    assert after["last_assistant_poll_ms"] == after["sim_ms"], "assistant poll not complete"
    assert after["next_assistant_poll_due_ms"] > after["sim_ms"], "assistant poll remains due"
    assert before["mainloop_initialized"] == after["mainloop_initialized"] == 1
    due = before["mainloop_next_due_ms"] <= after["sim_ms"]
    assert after["mainloop_counter"] == before["mainloop_counter"] + int(due), \
        "MainLoop callback count changed at the wrong time"
    if due:
        assert after["mainloop_last_ms"] == after["sim_ms"]
        assert after["mainloop_next_due_ms"] == after["sim_ms"] + 1000
    else:
        assert after["mainloop_last_ms"] == before["mainloop_last_ms"]
        assert after["mainloop_next_due_ms"] == before["mainloop_next_due_ms"]


def advance(browser: GameBrowser, backend: str, before: dict, milliseconds: int) -> dict:
    assert milliseconds == 100, "the arrival replay uses individual navigation ticks"
    browser.activate()
    browser.ev("window.xlqy_time('advance',0);true")
    seconds = browser.ev(R + ".timeline.seconds")
    post_clock(backend, "advance", milliseconds)
    browser.ev(f"window.xlqy_time('advance',{milliseconds});true")
    browser.wait(f"Math.abs({R}.timeline.seconds-{seconds + milliseconds / 1000})<0.0005")
    after = wait_phase(backend, expected_sim_ms=before["sim_ms"] + milliseconds,
                       poll_complete=True)
    if before["mainloop_initialized"]:
        check_phase_step(before, after, milliseconds)
    else:
        assert after["paused"] == 1 and after["sim_ms"] == before["sim_ms"] + milliseconds
    browser.settle_paint()
    return after


def observe(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r=" + R + ";const item=r.inventory_state?.bag?.find("
        "entry=>entry.name==='魔魄');return {character:r.character_state,"
        "quantity:item?.quantity??0,chat:r.chat,status:r.assistant_status_ui,"
        "player:r.player,map_name:r.map_name,timeline:r.timeline};})()"
    )


def assert_quiet(before: dict, current: dict, run_id: int) -> None:
    assert current["quantity"] == 1, "exchange consumed item before its arrival callback"
    assert all(current["character"][key] == before["character"][key]
               for key in REWARDS), "exchange rewarded before its arrival callback"
    assert current["status"]["running"] is True
    assert current["status"]["phase"] == "exchanging"
    assert current["status"]["run_id"] == run_id
    assert not any(line["text"] == EXHAUSTED for line in current["chat"]), \
        "exchange exhausted before consuming the owned item"


def assert_reward(before: dict, after: dict, run_id: int) -> str:
    assert after["quantity"] == 0, "first post-arrival callback did not consume the item"
    changed = [key for key in REWARDS
               if after["character"][key] != before["character"][key]]
    # Each 魔魄 gives experience (`soul_exchange` in data/v3/economy.json) and
    # one random source reward, which can be experience too.
    assert "exp" in changed and len(changed) <= 2 \
        and set(changed) <= {"exp", "numen", "gold"}, \
        f"expected experience and at most one more reward family, got {changed}"
    key = next((name for name in changed if name != "exp"), "exp")
    assert all(after["character"][name] > before["character"][name] for name in changed)
    assert after["status"]["running"] is True
    assert after["status"]["phase"] == "exchanging"
    assert after["status"]["run_id"] == run_id
    assert not any(line["text"] == EXHAUSTED for line in after["chat"])
    return key


def history(browser: GameBrowser, cursor: int, epoch: int) -> tuple[int, list[dict]]:
    batch = browser.ev(f"JSON.parse(window.xlqy_transport_history({cursor}))")
    assert batch["schema_version"] == 1 and batch["epoch"] == epoch
    assert batch["after"] == cursor and batch["gap"] is False, "transport history gap"
    assert batch["latest"] >= cursor
    assert [event["seq"] for event in batch["events"]] == list(
        range(cursor + 1, batch["latest"] + 1)
    ), "transport event order changed"
    return batch["latest"], batch["events"]


def validate_motion(events: list[dict], plan_ms: int, arrival_ms: int) -> dict:
    motion = [row for row in events if row.get("id") == ACTOR
              and row.get("event") in ("motion_plan", "motion_stopped")]
    assert [row["event"] for row in motion] == ["motion_plan", "motion_stopped"], \
        "exchange needs exactly one typed plan and arrived receipt"
    plan, stop = motion
    assert plan["map_id"] == stop["map_id"] == MAP
    assert plan["from"] == START and plan["raw_dest"] == DESTINATION
    assert isinstance(plan["endpoint"], list) and len(plan["endpoint"]) == 2
    assert plan["waypoint_count"] > 0 and plan["speed"] > 0
    assert plan["mounted"] is False and plan["movement_id"] > 0
    assert plan["server_time_ms"] == plan_ms
    assert stop["reason"] == "arrived" and stop["movement_id"] == plan["movement_id"]
    assert stop["seq"] > plan["seq"] and stop["server_time_ms"] == arrival_ms
    assert stop["server_time_ms"] > plan["server_time_ms"]
    x, y = stop["position"]
    assert abs(x - DESTINATION[0]) < 200 and abs(y - DESTINATION[1]) < 100
    return {"plan": plan, "arrived": stop}


def wait_for_history_event(browser: GameBrowser, cursor: int, event: str) -> None:
    browser.wait(
        "JSON.parse(window.xlqy_transport_history(" + str(cursor) + ")).events.some("
        "row=>row.event===" + json.dumps(event) + "&&row.id===" + json.dumps(ACTOR) + ")"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    validate_url(args.url, args.backend_url)
    fixture = fixture_identity()
    work_dir, out = args.work_dir.resolve(), args.out.resolve()
    assert work_dir != out and not work_dir.exists() and not out.exists(), \
        "preserve dedicated Pwright state and prior evidence"
    work_dir.mkdir(parents=True)
    out.mkdir(parents=True)
    report: dict[str, object] = {"scenario": "assistant-exchange-full-arrival",
                                 "status": "running", "passed": False, "fixture": fixture}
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
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
        preflight = browser.websocket_preflight()
        assert preflight["opened"] is True
        browser.pw("wait-until",
                   "(()=>{const r=" + R + ";return r.hud?.name==='" + CHARACTER + "'"
                   "&&r.map?.ready===true&&r.map?.background?.failed===0"
                   "&&r.map?.background?.loaded===r.map?.background?.expected"
                   "&&r.map?.textures?.failed===0&&r.player?.sprite_drawn===true"
                   "&&r.actor_sprites?.failed===0&&r.actor_sprites?.loaded===r.actor_count"
                   "&&r.assistant_status_ui?.synchronized===true"
                   "&&r.assistant_config_ui?.initialized===true;})()",
                   "--timeout", "180000")
        browser.ready()
        browser.activate()
        browser.ev("window.xlqy_time('advance',0);true")
        post_clock(args.backend_url, "pause")
        paused = True
        browser.ev("window.xlqy_time('pause',0);true")
        browser.wait(R + ".timeline.paused===true")
        phase = wait_phase(args.backend_url)
        assert phase["paused"] == 1
        for _ in range(12):
            if phase["mainloop_initialized"]:
                break
            phase = advance(browser, args.backend_url, phase, 100)
        assert phase["mainloop_initialized"] == 1, "MainLoop clock never initialized"
        assert phase["mainloop_next_due_ms"] > phase["sim_ms"]

        before = observe(browser)
        assert before["map_name"] == MAP and before["quantity"] == 1
        assert before["character"]["name"] == CHARACTER
        assert before["player"]["confirmed"] == START
        baseline = browser.ev("JSON.parse(window.xlqy_transport_history(0))")
        # Startup may legitimately overrun the 128-event ring before this
        # scenario begins. The cursor starts at latest; all later reads must
        # be gap-free within the actual exchange replay.
        assert baseline["schema_version"] == 1
        cursor, epoch = baseline["latest"], baseline["epoch"]
        report["before"] = before
        report["websocket"] = preflight
        report["initial_phase"] = phase

        browser.click("hud.assistant-toggle")
        browser.click("assistant.tab.基本设置")
        browser.click("assistant.exchange.kind")
        browser.wait(R + ".semantic_ids.includes('assistant.exchange.kind.choice.1')")
        browser.click("assistant.exchange.kind.choice.1")
        browser.click("assistant.exchange.start")
        browser.wait(R + ".assistant_status_ui.phase==='exchanging'")
        started = observe(browser)
        run_id = started["status"]["run_id"]
        assert isinstance(run_id, int) and run_id > 0
        assert_quiet(before, started, run_id)

        events: list[dict] = []
        samples: list[dict] = []
        plan_phase = None
        for _ in range(12):
            previous = phase
            phase = advance(browser, args.backend_url, phase, 100)
            if phase["mainloop_counter"] > previous["mainloop_counter"]:
                plan_phase = phase
                wait_for_history_event(browser, cursor, "motion_plan")
            cursor, fresh = history(browser, cursor, epoch)
            events.extend(fresh)
            current = observe(browser)
            assert_quiet(before, current, run_id)
            samples.append({"phase": phase, "quantity": current["quantity"],
                            "rewards": {key: current["character"][key] for key in REWARDS}})
            if plan_phase is not None:
                break
        assert plan_phase is not None, "first MainLoop callback did not plan navigation"
        assert len([e for e in events if e.get("id") == ACTOR
                    and e.get("event") == "motion_plan"]) == 1
        browser.pw("screenshot", "--filename", str(out / "exchange-arrival-plan.png"))

        arrival_phase = None
        for _ in range(100):
            phase = advance(browser, args.backend_url, phase, 100)
            cursor, fresh = history(browser, cursor, epoch)
            events.extend(fresh)
            current = observe(browser)
            assert_quiet(before, current, run_id)
            samples.append({"phase": phase, "quantity": current["quantity"],
                            "rewards": {key: current["character"][key] for key in REWARDS}})
            if any(e.get("id") == ACTOR and e.get("event") == "motion_stopped"
                   for e in fresh):
                arrival_phase = phase
                break
        assert arrival_phase is not None, "source route never reached exchange rectangle"
        transport = validate_motion(events, plan_phase["sim_ms"], arrival_phase["sim_ms"])
        stop_position = transport["arrived"]["position"]
        browser.wait("(()=>{const p=" + R + ".player;return p.moving===false"
                     "&&p.route_destination===null&&p.confirmed[0]===" + str(stop_position[0])
                     + "&&p.confirmed[1]===" + str(stop_position[1]) + ";})()")
        arrived = observe(browser)
        assert_quiet(before, arrived, run_id)
        browser.pw("screenshot", "--filename", str(out / "exchange-arrival-arrived.png"))

        quiet_after_arrival = 0
        reward_phase = None
        for _ in range(12):
            previous = phase
            phase = advance(browser, args.backend_url, phase, 100)
            cursor, fresh = history(browser, cursor, epoch)
            events.extend(fresh)
            if phase["mainloop_counter"] == previous["mainloop_counter"]:
                quiet_after_arrival += 1
                assert_quiet(before, observe(browser), run_id)
                continue
            reward_phase = phase
            browser.wait("(()=>{const r=" + R + ";return !r.inventory_state.bag"
                         ".some(item=>item.name==='魔魄');})()")
            break
        assert reward_phase is not None, "next MainLoop callback did not arrive"
        assert quiet_after_arrival > 0, "fixture did not expose an intervening 100 ms tick"
        rewarded = observe(browser)
        reward_family = assert_reward(before, rewarded, run_id)
        assert reward_phase["sim_ms"] > transport["arrived"]["server_time_ms"]
        assert reward_phase["mainloop_counter"] > arrival_phase["mainloop_counter"]
        browser.pw("screenshot", "--filename", str(out / "exchange-arrival-reward.png"))

        exhausted_phase = None
        for _ in range(12):
            previous = phase
            phase = advance(browser, args.backend_url, phase, 100)
            cursor, fresh = history(browser, cursor, epoch)
            events.extend(fresh)
            if phase["mainloop_counter"] == previous["mainloop_counter"]:
                assert observe(browser)["quantity"] == 0
                continue
            exhausted_phase = phase
            browser.wait("(()=>{const r=" + R + ";return r.assistant_status_ui.running===false"
                         "&&r.assistant_status_ui.phase==='idle'"
                         "&&r.chat.some(line=>line.text==='" + EXHAUSTED + "');})()")
            break
        assert exhausted_phase is not None, "next callback did not finish exhausted exchange"
        finished = observe(browser)
        assert finished["quantity"] == 0
        assert all(finished["character"][key] == rewarded["character"][key]
                   for key in REWARDS), "exhaustion changed rewards"
        validate_motion(events, plan_phase["sim_ms"], arrival_phase["sim_ms"])

        report.update(status="passed", passed=True, plan_phase=plan_phase,
                      arrival_phase=arrival_phase, reward_phase=reward_phase,
                      exhausted_phase=exhausted_phase, samples=samples,
                      transport=transport, reward_family=reward_family,
                      rewarded=rewarded, finished=finished,
                      screenshots=["exchange-arrival-plan.png", "exchange-arrival-arrived.png",
                                   "exchange-arrival-reward.png"])
    except Exception as error:
        # GameBrowser command failures may contain the credential-bearing URL.
        message = str(error) if isinstance(error, AssertionError) else type(error).__name__
        report.update(status="failed", passed=False, error=message)
        raise AssertionError(message) from None
    finally:
        if paused:
            try:
                post_clock(args.backend_url, "resume")
            except Exception as error:
                cleanup_errors.append(type(error).__name__ + " resuming server clock")
        if opened:
            try:
                browser.pw("close")
            except Exception as error:
                cleanup_errors.append(type(error).__name__ + " closing Pwright tab")
        if cleanup_errors:
            report.update(status="failed", passed=False, cleanup_errors=cleanup_errors)
        (out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        if cleanup_errors:
            raise AssertionError("arrival replay cleanup failed")


if __name__ == "__main__":
    main()
