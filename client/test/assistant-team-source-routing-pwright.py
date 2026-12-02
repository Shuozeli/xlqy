"""Prove the source Assistant team-message routing through real Chrome/Pwright."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
from pathlib import Path
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def post(url: str) -> dict:
    with urlopen(Request(url, method="POST"), timeout=15) as response:
        return {"url": url, "status": response.status, "bytes": len(response.read())}


def foreground(browser: GameBrowser) -> None:
    """Bring this task-owned tab forward before driving canvas/RAF input."""
    state = json.loads((browser.work_dir / ".pwright" / "state.json").read_text())
    tab = state.get("active_tab")
    if not tab:
        raise AssertionError("Pwright task state has no active tab")
    browser.pw("tab-select", tab)
    browser.wait("document.visibilityState==='visible'")
    browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")


def login_character(browser: GameBrowser, url: str, account: str, name: str) -> dict:
    """Enter one predeclared, independently authenticated nearby character."""
    browser.pw("open", url)
    browser.wait("document.visibilityState==='visible'&&window.xlqy_ready===true")
    websocket = browser.websocket_preflight()
    browser.forget_remembered_login()
    browser.click("session.login.clear")
    for field, value in (("account", account), ("password", "play")):
        browser.click("session.login." + field)
        for character in value:
            browser.pw("press", character)
    browser.click("session.login.submit")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.enter")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()
    observed = browser.ev(
        "(()=>{const r="
        + R
        + ";return {name:r.player.name,map:r.map_name,player_sprite:r.player.sprite_drawn,"
        "actor_sprites:r.actor_sprites};})()"
    )
    if observed["name"] != name:
        raise AssertionError(f"selected {name!r}, observed {observed['name']!r}")
    return {"account": account, "character": name, "websocket": websocket, **observed}


def configure_running_auto_team_off(browser: GameBrowser) -> dict:
    """Start the Assistant with the source auto-team checkbox explicitly off."""
    foreground(browser)
    browser.click("hud.assistant-toggle")
    browser.click("assistant.tab.基本设置")
    browser.wait(C + ".initialized===true")
    for code, kind in (
        (0, "pickup"),
        (1, "skin"),
        (2, "gather"),
        (3, "mine"),
        (4, "combat"),
    ):
        if browser.ev(C + f".draft_activities.some(a=>a.kind==='{kind}'&&a.enabled)"):
            browser.click(f"assistant.activity.{code}.toggle")
    if browser.ev(C + ".draft_auto_team"):
        browser.click("assistant.auto-team.master")
    if browser.ev(C + ".dirty"):
        browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    if browser.ev(C + ".saved_auto_team"):
        raise AssertionError("authoritative auto-team setting remained enabled")
    # A successful source Apply closes the tool window. Reopen it before using
    # the original footer checkbox; default-off profiles may not need Apply.
    if "Assistant" not in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
        browser.click("hud.assistant-toggle")
    browser.wait(R + ".semantic_ids.includes('assistant.start')")
    browser.click("assistant.start")
    browser.wait(R + ".assistant_status_ui.running===true")
    browser.click("assistant.close")
    configured = browser.ev(
        "(()=>{const r="
        + R
        + ";return {running:r.assistant_status_ui.running,phase:r.assistant_status_ui.phase,"
        "saved_auto_team:r.assistant_config_ui.saved_auto_team,"
        "saved_activities:r.assistant_config_ui.saved_activities,"
        "config_revision:r.assistant_status_ui.config_revision};})()"
    )
    if any(activity["enabled"] for activity in configured["saved_activities"]):
        raise AssertionError(f"routing target retained a movement activity: {configured}")
    return configured


def select_nearby(browser: GameBrowser, target: str) -> int:
    if "Nearby" not in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
        browser.click("hud.action.interact")
    browser.wait(
        "(()=>{const n="
        + R
        + ".window?.nearby?.players??[];return n.some(p=>p.name==="
        + json.dumps(target)
        + ");})()"
    )
    players = browser.ev(R + ".window.nearby.players")
    index = next((index for index, player in enumerate(players) if player["name"] == target), -1)
    if index < 0:
        raise AssertionError(f"nearby target {target!r} disappeared")
    browser.click(f"nearby.player.{index}")
    return index


def invite(browser: GameBrowser, target: str) -> dict:
    foreground(browser)
    index = select_nearby(browser, target)
    browser.click("nearby.action.0")
    return {"target": target, "nearby_index": index}


def observation(browser: GameBrowser) -> dict:
    foreground(browser)
    return browser.ev(
        "(()=>{const r="
        + R
        + ";return {assistant:r.assistant_status_ui,auto_team:r.assistant_config_ui.saved_auto_team,"
        "team_state:r.team_state,message_tip:r.window?.message_tip??null,last_action:r.last_action,"
        "nearby:r.window?.nearby??null,chat:(r.chat??[]).slice(-5)};})()"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--server-http-base", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--server-binary", type=Path, required=True)
    parser.add_argument("--client-dist", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    options.server_binary = options.server_binary.resolve()
    options.client_dist = options.client_dist.resolve()
    assert not options.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not options.out.exists(), "preserve prior browser evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browsers = {
        role: GameBrowser(options.work_dir / role)
        for role in (
            "running_leader",
            "running_target",
            "control_leader",
            "stopped_target",
        )
    }
    for browser in browsers.values():
        browser.work_dir.mkdir()

    identities = {
        "running_leader": ("assistant-team-leader", "TeamLead"),
        "running_target": ("assistant-team-running", "TeamRun"),
        "control_leader": ("assistant-team-control-leader", "CtrlLead"),
        "stopped_target": ("assistant-team-stopped", "TeamCtrl"),
    }
    opened: list[GameBrowser] = []
    report: dict[str, object] = {
        "scenario": "source-assistant-team-message-routing",
        "status": "running",
        "url": options.url,
        "chrome": chrome,
    }
    paused = False
    try:
        # Arrange pair one: two genuine WebSocket sessions are declared at
        # nearby positions. Only the target runs the Assistant, with the
        # original auto-team checkbox explicitly off.
        players = {}
        screenshots = {}
        for role in ("running_leader", "running_target"):
            browser = browsers[role]
            account, name = identities[role]
            players[role] = login_character(browser, options.url, account, name)
            opened.append(browser)
        report["players"] = players
        report["simulation_pause"] = post(
            options.server_http_base.rstrip("/") + "/debug/simulation/pause"
        )
        paused = True
        running = configure_running_auto_team_off(browsers["running_target"])
        report["running_configuration"] = running
        if running["running"] is not True or running["saved_auto_team"] is not False:
            raise AssertionError(f"invalid running target configuration: {running}")
        # Act/Assert pair one: GameMain.cpp routes this invitation through
        # AutoJoinTeam because the Assistant is running. The unchecked source
        # handler consumes the message without prompting or joining.
        invitations = [
            invite(browsers["running_leader"], identities["running_target"][1]),
        ]
        foreground(browsers["running_target"])
        browsers["running_target"].ev(
            "new Promise(resolve=>setTimeout(()=>resolve(true),1200))"
        )
        routed = observation(browsers["running_target"])
        report["routed_running_target"] = routed
        report["leader_after_routed"] = observation(browsers["running_leader"])
        if routed["assistant"]["running"] is not True:
            raise AssertionError("Assistant stopped before routed-message assertion")
        if routed["auto_team"] is not False:
            raise AssertionError("routed target no longer has auto-team disabled")
        if routed["team_state"]["pending_invitation"] is not None:
            raise AssertionError(f"running target retained a prompt: {routed}")
        if routed["team_state"]["leader"]:
            raise AssertionError(f"unchecked target unexpectedly joined: {routed}")
        if routed["message_tip"] is not None:
            raise AssertionError(f"running target exposed a manual message tip: {routed}")

        for role in ("running_leader", "running_target"):
            browser = browsers[role]
            path = options.out / f"{role}.png"
            foreground(browser)
            browser.pw("screenshot", "--filename", str(path))
            screenshots[role] = path.name
            browser.pw("close")
            opened.remove(browser)

        # Arrange pair two: use an independent leader and target so the
        # stopped-Assistant control cannot inherit pair one's party state.
        for role in ("control_leader", "stopped_target"):
            browser = browsers[role]
            account, name = identities[role]
            players[role] = login_character(browser, options.url, account, name)
            opened.append(browser)
        report["players"] = players
        stopped_before = observation(browsers["stopped_target"])
        report["stopped_before"] = stopped_before
        if stopped_before["assistant"]["running"] is not False:
            raise AssertionError("control target unexpectedly runs the Assistant")

        # Act/Assert pair two: with no running Assistant, the ordinary source
        # invitation must remain a visible, manually actionable prompt.
        invitations.append(
            invite(browsers["control_leader"], identities["stopped_target"][1])
        )
        foreground(browsers["stopped_target"])
        browsers["stopped_target"].ev(
            "new Promise(resolve=>setTimeout(()=>resolve(true),1200))"
        )
        manual = observation(browsers["stopped_target"])
        report["manual_stopped_target"] = manual
        report["leader_after_manual"] = observation(browsers["control_leader"])
        report["invitations"] = invitations

        # Assert: an unchecked running source Assistant consumes the prompt but
        # does not join. The stopped control receives an observable prompt.
        if manual["team_state"]["pending_invitation"] != identities["control_leader"][1]:
            raise AssertionError(f"stopped target lacks pending invitation: {manual}")
        tip = manual["message_tip"] or {}
        if (
            tip.get("kind") != "team-invitation"
            or tip.get("actor") != identities["control_leader"][1]
        ):
            raise AssertionError(f"stopped target lacks source manual prompt: {manual}")

        for role in ("control_leader", "stopped_target"):
            browser = browsers[role]
            path = options.out / f"{role}.png"
            foreground(browser)
            browser.pw("screenshot", "--filename", str(path))
            screenshots[role] = path.name
        js = next(options.client_dist.glob("*.js"))
        wasm = next(options.client_dist.glob("*_bg.wasm"))
        report.update(
            status="passed",
            players=players,
            running_configuration=running,
            stopped_before=stopped_before,
            invitations=invitations,
            routed_running_target=routed,
            manual_stopped_target=manual,
            screenshots=screenshots,
            server_binary_sha256=sha256(options.server_binary),
            client={
                "index_sha256": sha256(options.client_dist / "index.html"),
                "javascript_sha256": sha256(js),
                "wasm_sha256": sha256(wasm),
            },
        )
    except Exception as error:
        report.update(status="failed", error=repr(error))
        raise
    finally:
        if paused:
            try:
                report["simulation_resume"] = post(
                    options.server_http_base.rstrip("/") + "/debug/simulation/resume"
                )
            except OSError as error:
                report["simulation_resume"] = {"error": repr(error)}
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        for browser in reversed(opened):
            try:
                browser.pw("close")
            except subprocess.CalledProcessError:
                pass


if __name__ == "__main__":
    main()
