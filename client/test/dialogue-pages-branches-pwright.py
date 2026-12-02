"""Real-pointer dialogue capability, pagination, reconnect and branch E2E."""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

INVALID_MESSAGES = {
    "对话响应无效，请使用当前显示的选项",
    "当前没有可继续的对话",
}


def invalid_dialogue_messages(render: dict) -> list[str]:
    return [
        row["text"]
        for row in render.get("chat", [])
        if row.get("text") in INVALID_MESSAGES
    ]


def assess(checkpoints: dict, actions: list[dict]) -> dict:
    opening = checkpoints.get("opening") or {}
    first_branch = checkpoints.get("first_branch") or {}
    alternate = checkpoints.get("alternate_branch") or {}
    reconnected = checkpoints.get("reconnected")
    fresh = checkpoints.get("fresh") or {}
    checks = {
        "source_choice_prompt": len((checkpoints.get("choice") or {}).get("options", []))
        == 2,
        "multi_page_source_line": first_branch.get("page_count", 0) > 1,
        "local_pages_preserve_capability": all(
            row["interaction_id"] == first_branch.get("interaction_id")
            and row["node_id"] == first_branch.get("node_id")
            for row in checkpoints.get("local_pages", [])
        ),
        "reconnect_clears_interruption": reconnected is None,
        "reconnect_issues_fresh_capability": bool(fresh.get("interaction_id"))
        and fresh.get("interaction_id") != opening.get("interaction_id"),
        "alternate_branches_distinct": bool(alternate.get("node_id"))
        and alternate.get("node_id") != first_branch.get("node_id"),
        "real_pointer_controls": len(actions) >= 6
        and all(row.get("driver") == "real-pointer" for row in actions),
        "double_clicks_exercised": sum(row.get("click_count") == 2 for row in actions)
        >= 2,
        "no_invalid_response_chat": not checkpoints.get("invalid_messages"),
    }
    return {"passed": all(checks.values()), "checks": checks}


def prepare_output(path: Path) -> None:
    assert not path.exists(), "preserve prior dialogue evidence"
    path.parent.mkdir(parents=True, exist_ok=True)


def render(browser: GameBrowser) -> dict:
    return browser.ev("JSON.parse(window.xlqy_render())")


def pointer(
    browser: GameBrowser,
    identifier: str,
    actions: list[dict],
    *,
    click_count: int = 1,
) -> None:
    x, y = browser.ev(
        "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier)
        + ");if(!n?.visible||!n.rect)throw Error('missing visible dialogue control');"
        "const r=n.rect,c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);"
        "return [Math.round(c.left+(c.width-800*s)/2+(r.x+r.width/2)/100*s),"
        "Math.round(c.top+(c.height-600*s)/2+(r.y+r.height/2)/100*s)];})()"
    )
    browser.pw("hover-at", str(x), str(y))
    browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")
    browser.pw("click-at", str(x), str(y), "--click-count", str(click_count))
    actions.append(
        {
            "driver": "real-pointer",
            "target": identifier,
            "click_count": click_count,
            "point": [x, y],
        }
    )


def open_player(browser: GameBrowser, url: str, character: str) -> None:
    browser.pw("goto", url)
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),"
        "r=JSON.parse(window.xlqy_render());"
        f"return s.screen==='Game'&&r.hud?.name==={json.dumps(character)};}})()"
    )
    browser.ready()
    browser.ev("window.xlqy_debug?.(true);true")


def talk(browser: GameBrowser, npc_name: str) -> dict:
    npc = browser.ev(
        "(()=>{const e=JSON.parse(window.xlqy_render()).entities.find(e=>e.name==="
        + json.dumps(npc_name)
        + ");if(!e?.id)throw Error('missing source NPC');return {id:e.id,name:e.name};})()"
    )
    browser.ev(f"window.xlqy_cmd('clickid '+{json.dumps(npc['id'])});true")
    browser.ev("window.xlqy_time('advance',1);true")
    browser.wait(
        "JSON.parse(window.xlqy_render()).dialogue?.speaker===" + json.dumps(npc_name)
    )
    return render(browser)["dialogue"]


def screenshot(browser: GameBrowser, folder: Path, name: str) -> None:
    browser.pw("screenshot", "--filename", str((folder / f"{name}.png").resolve()))


def collect_invalid(browser: GameBrowser, checkpoints: dict) -> None:
    checkpoints["invalid_messages"].extend(invalid_dialogue_messages(render(browser)))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pages-url", required=True)
    parser.add_argument("--branches-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    prepare_output(options.out)
    options.work_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)

    browser = GameBrowser(options.work_dir)
    folder = options.out.parent
    actions: list[dict] = []
    checkpoints: dict = {"local_pages": [], "invalid_messages": []}
    report = {"status": "running", "scenario": "dialogue-pages-branches-capability"}
    try:
        browser.pw("open", options.pages_url)
        open_player(browser, options.pages_url, "翻页甲")

        checkpoints["opening"] = talk(browser, "故事老人")
        screenshot(browser, folder, "00-opening")
        pointer(browser, "dialogue.continue", actions)
        browser.wait("JSON.parse(window.xlqy_render()).dialogue?.options?.length===2")
        checkpoints["choice"] = render(browser)["dialogue"]

        # One genuine CDP double click must still submit exactly one response.
        choice_identity = checkpoints["choice"]
        pointer(browser, "dialogue.choice.0", actions, click_count=2)
        browser.wait(
            "(()=>{const d=JSON.parse(window.xlqy_render()).dialogue;"
            f"return d&&d.node_id!=={json.dumps(choice_identity['node_id'])};}})()"
        )
        checkpoints["first_branch"] = render(browser)["dialogue"]
        collect_invalid(browser, checkpoints)
        screenshot(browser, folder, "01-first-branch")
        first = checkpoints["first_branch"]
        assert first["page_count"] > 1

        for page in range(1, first["page_count"]):
            pointer(browser, "dialogue.continue", actions)
            browser.wait(f"JSON.parse(window.xlqy_render()).dialogue?.page==={page}")
            current = render(browser)["dialogue"]
            checkpoints["local_pages"].append(current)

        # The final local page emits one server response even under double click.
        before_final = render(browser)["dialogue"]
        pointer(browser, "dialogue.continue", actions, click_count=2)
        browser.wait(
            "(()=>{const d=JSON.parse(window.xlqy_render()).dialogue;"
            f"return !d||d.interaction_id!=={json.dumps(before_final['interaction_id'])}"
            f"||d.node_id!=={json.dumps(before_final['node_id'])};}})()"
        )
        checkpoints["after_final"] = render(browser).get("dialogue")
        collect_invalid(browser, checkpoints)
        screenshot(browser, folder, "02-after-final")

        # Tear down the transport, then reconnect the same declared character.
        browser.pw("goto", "about:blank")
        open_player(browser, options.pages_url, "翻页甲")
        browser.wait("JSON.parse(window.xlqy_render()).dialogue===null")
        checkpoints["reconnected"] = render(browser).get("dialogue")
        checkpoints["fresh"] = talk(browser, "故事老人")
        collect_invalid(browser, checkpoints)
        screenshot(browser, folder, "03-fresh-after-reconnect")

        open_player(browser, options.branches_url, "分支乙")
        talk(browser, "故事老人")
        pointer(browser, "dialogue.continue", actions)
        browser.wait("JSON.parse(window.xlqy_render()).dialogue?.options?.length===2")
        second_choice = render(browser)["dialogue"]
        pointer(browser, "dialogue.choice.1", actions, click_count=2)
        browser.wait(
            "(()=>{const d=JSON.parse(window.xlqy_render()).dialogue;"
            f"return d&&d.node_id!=={json.dumps(second_choice['node_id'])};}})()"
        )
        checkpoints["alternate_branch"] = render(browser)["dialogue"]
        screenshot(browser, folder, "04-alternate-branch")

        collect_invalid(browser, checkpoints)
        result = assess(checkpoints, actions)
        report.update(
            status="passed" if result["passed"] else "failed",
            passed=result["passed"],
            checks=result["checks"],
            actions=actions,
            checkpoints=checkpoints,
        )
        assert result["passed"], result["checks"]
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error))
        try:
            report["failure_render"] = render(browser)
            screenshot(browser, folder, "failure")
        except Exception as capture_error:  # noqa: BLE001 - retain primary failure
            report["capture_error"] = repr(capture_error)
        raise
    finally:
        options.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        try:
            browser.pw("close")
        except Exception as cleanup_error:  # noqa: BLE001 - retain cleanup failure
            report["cleanup_error"] = repr(cleanup_error)
        print(json.dumps({"status": report["status"], "checks": report.get("checks")}, ensure_ascii=False))


if __name__ == "__main__":
    main()
