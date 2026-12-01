"""Exercise the source Assistant task-page NPC navigation in real Chrome."""

from __future__ import annotations

import os
import argparse
import hashlib
import json
import subprocess
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

ACCOUNT = "assistant-task-account"
CHARACTER = "任务助手甲"
R = "JSON.parse(window.xlqy_render())"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()



def static_asset_base(backend_url: str) -> str:
    """Static origin of assets/ (XLQY_STATIC_ASSET_BASE, set by the Rust
    harness); the game server serves no art since db643371b."""
    return os.environ.get("XLQY_STATIC_ASSET_BASE", backend_url).rstrip("/")

def build_url(base_url: str, backend_url: str, ws_url: str) -> str:
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            "asset-base": static_asset_base(backend_url),
            "account": ACCOUNT,
            "password": "dev",
            "char": CHARACTER,
            "profession": "2",
            "debug-simulation": "1",
            "ws-url": ws_url,
            "server-http-base": backend_url.rstrip("/"),
        }
    )


def post(endpoint: str) -> int:
    with urlopen(Request(endpoint, method="POST"), timeout=30) as response:
        response.read()
        return response.status


def rendered(browser: GameBrowser) -> dict:
    return browser.ev(R)


def client_clock(browser: GameBrowser, command: str, milliseconds: int = 0) -> None:
    browser.ev(
        "(()=>{window.xlqy_time("
        + json.dumps(command)
        + ","
        + str(milliseconds)
        + ");return true;})()"
    )


def visible_nodes(browser: GameBrowser, prefix: str) -> list[dict]:
    return browser.ev(
        "(()=>"
        + R
        + ".ui_trace.nodes.filter(n=>n.visible&&n.rect&&n.id.startsWith("
        + json.dumps(prefix)
        + ")))()"
    )


def node_text(node: dict) -> str:
    component = node.get("components", {}).get("text_value")
    if isinstance(component, str) and component:
        return component
    paints = node.get("paint", [])
    return "".join(
        str(paint.get("value", ""))
        for paint in paints
        if paint.get("kind") == "text"
    )


def control(browser: GameBrowser, identifier: str) -> dict:
    return browser.ev(
        "(()=>{const n="
        + R
        + ".ui_trace.nodes.filter(n=>n.id==="
        + json.dumps(identifier)
        + ");if(n.length!==1)throw Error('expected one control');return n[0];})()"
    )


def sprite_gate(view: dict) -> dict:
    gate = {
        "player_sprite_drawn": view["player"]["sprite_drawn"],
        "map_ready": view["map"]["ready"],
        "map_failed_textures": view["map"]["textures"]["failed"],
        "actor_sprites": view["actor_sprites"],
        "unavailable_actors": [
            {"id": actor["id"], "name": actor["name"]}
            for actor in view["entities"]
            if not actor["has_sprite"] or actor["rendered_as"] != "sprite"
        ],
    }
    assert gate["player_sprite_drawn"] is True, gate
    assert gate["map_ready"] is True and gate["map_failed_textures"] == 0, gate
    assert gate["actor_sprites"]["failed"] == 0, gate
    assert not gate["unavailable_actors"], gate
    return gate


def assess(evidence: dict) -> dict[str, bool]:
    start = evidence["navigation"]["start"]
    destination = evidence["navigation"]["destination"]
    finish = evidence["navigation"]["finish"]
    start_distance = ((destination[0] - start[0]) ** 2 + (destination[1] - start[1]) ** 2) ** 0.5
    finish_distance = (
        (destination[0] - finish[0]) ** 2 + (destination[1] - finish[1]) ** 2
    ) ** 0.5
    checks = {
        "source_task_rows_present": evidence["task_rows"] > 0,
        "source_npc_rows_present": evidence["npc_rows"] > 0,
        "refresh_clears_selection": evidence["refresh"]["navigate_disabled"] is True,
        "selection_enables_navigation": evidence["selection"]["navigate_enabled"] is True,
        "real_pointer_source_sequence": [row["target"] for row in evidence["pointer_actions"]]
        == [
            "hud.assistant-toggle",
            "assistant.tab.任务助手",
            evidence["selection"]["row_id"],
            "assistant.tasks.refresh",
            evidence["navigation"]["row_id"],
            "assistant.tasks.navigate",
        ]
        and all(row["driver"] == "real-pointer" for row in evidence["pointer_actions"]),
        "selected_named_npc": bool(evidence["navigation"]["npc_name"].strip()),
        "production_destination_distinct": start_distance >= 96,
        "production_motion_progress": evidence["navigation"]["elapsed_ms"] > 0
        and finish_distance + 4 < start_distance,
        "render_gate_healthy": all(
            gate["player_sprite_drawn"]
            and gate["map_ready"]
            and gate["map_failed_textures"] == 0
            and gate["actor_sprites"]["failed"] == 0
            and not gate["unavailable_actors"]
            for gate in evidence["sprite_gates"]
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
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists() and not options.out.exists()
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    url = build_url(options.base_url, options.backend_url, options.ws_url)
    evidence: dict[str, object] = {
        "status": "running",
        "scenario": "source-assistant-task-npc-navigation",
        "url": url,
        "chrome": chrome,
        "pointer_actions": [],
        "screenshots": [],
        "sprite_gates": [],
    }
    opened = False
    try:
        # Arrange: an isolated production server owns authentication, map data,
        # pathfinding and the controlled clock. Pwright owns all UI input.
        browser.pw("open", url)
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&r.player.name==="
            + json.dumps(CHARACTER, ensure_ascii=False)
            + ";})()"
        )
        browser.ready()
        evidence["websocket"] = browser.websocket_preflight()
        browser.ev("window.xlqy_debug?.(true);true")
        assert post(options.backend_url.rstrip("/") + "/debug/simulation/pause") == 204
        client_clock(browser, "pause")
        evidence["sprite_gates"].append(sprite_gate(rendered(browser)))

        # Act: follow Assistant.cpp FormShow/Button7/Button1 with real canvas
        # pointer input: open, choose the task page, select, refresh, reselect,
        # and invoke the source-labelled navigation button.
        for identifier in ("hud.assistant-toggle", "assistant.tab.任务助手"):
            browser.click(identifier)
            evidence["pointer_actions"].append(
                {"driver": "real-pointer", "target": identifier}
            )
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab==='任务助手'"
        )
        npc_nodes = visible_nodes(browser, "assistant.tasks.npc.")
        task_nodes = visible_nodes(browser, "assistant.tasks.row.")
        assert npc_nodes and task_nodes
        evidence["npc_rows"] = len(npc_nodes)
        evidence["task_rows"] = len(task_nodes)
        evidence["screenshots"].append(
            screenshot(browser, options.out / "01-task-page.png")
        )

        first_row = npc_nodes[0]
        browser.click(first_row["id"])
        evidence["pointer_actions"].append(
            {"driver": "real-pointer", "target": first_row["id"]}
        )
        browser.wait(
            "(()=>{const n="
            + R
            + ".ui_trace.nodes.find(n=>n.id==='assistant.tasks.navigate');"
            "return n?.visible&&n.interaction!=='disabled';})()"
        )
        evidence["selection"] = {
            "row_id": first_row["id"],
            "npc_name": node_text(first_row),
            "navigate_enabled": control(browser, "assistant.tasks.navigate")["interaction"]
            != "disabled",
        }
        browser.click("assistant.tasks.refresh")
        evidence["pointer_actions"].append(
            {"driver": "real-pointer", "target": "assistant.tasks.refresh"}
        )
        browser.wait(
            "(()=>{const n="
            + R
            + ".ui_trace.nodes.find(n=>n.id==='assistant.tasks.navigate');"
            "return n?.visible&&n.interaction==='disabled';})()"
        )
        evidence["refresh"] = {
            "navigate_disabled": control(browser, "assistant.tasks.navigate")["interaction"]
            == "disabled"
        }

        # The source list preserves `.npc` section order; the deterministic
        # Hangzhou fixture starts far from its first row, 铁铺掌柜. Select that
        # exact row again after refresh and exercise Button1 once.
        start = rendered(browser)["player"]["confirmed"]
        row = visible_nodes(browser, "assistant.tasks.npc.")[0]
        assert node_text(row) == "铁铺掌柜", row
        browser.click(row["id"])
        evidence["pointer_actions"].append(
            {"driver": "real-pointer", "target": row["id"]}
        )
        browser.click("assistant.tasks.navigate")
        evidence["pointer_actions"].append(
            {"driver": "real-pointer", "target": "assistant.tasks.navigate"}
        )
        browser.wait(R + ".player.last_navigation_request!==null")
        destination = rendered(browser)["player"]["last_navigation_request"]

        elapsed_ms = 0
        finish = start
        while elapsed_ms < 15_000:
            assert (
                post(
                    options.backend_url.rstrip("/")
                    + "/debug/simulation/advance/500"
                )
                == 204
            )
            client_clock(browser, "advance", 500)
            elapsed_ms += 500
            finish = rendered(browser)["player"]["confirmed"]
            if finish != start:
                break
        evidence["navigation"] = {
            "row_id": row["id"],
            "npc_name": node_text(row),
            "start": start,
            "destination": destination,
            "finish": finish,
            "elapsed_ms": elapsed_ms,
        }
        evidence["sprite_gates"].append(sprite_gate(rendered(browser)))
        evidence["screenshots"].append(
            screenshot(browser, options.out / "02-navigation-started.png")
        )

        # Assert: static presence is insufficient; the selected original NPC
        # row must result in a production path and measurable progress.
        evidence["checks"] = assess(evidence)
        evidence["status"] = "passed"
    except Exception as error:
        evidence["status"] = "failed"
        evidence["error"] = repr(error)
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(evidence, ensure_ascii=False, indent=2) + "\n"
        )
        if opened:
            browser.pw("close")


if __name__ == "__main__":
    main()
