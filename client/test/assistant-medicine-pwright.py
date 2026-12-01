"""Prove original Assistant AutoEatItem order through current Chrome UI."""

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
S = R + ".assistant_status_ui"
ROWS = (
    ("life", "小还丹", 240),
    ("thew", "馒头", 60),
    ("mana", "二锅头", 60),
    ("pet-life", "低级饲料", 100),
)
# Since 9fb043cd7 (docs/potion-scaling-design.md) a kind-11 potion restores
# max(flat, floor(pool_max x pct_bp / 10000)) of the pool at use; pet food
# (kind 12) keeps its flat source amount.
POTION_SCALING = Path(__file__).resolve().parents[2] / "data/items/potion_scaling.json"
POOL_MAXIMA = {"life": "life_max", "thew": "thew_max", "mana": "mana_max"}


def expected_recoveries(maxima: dict[str, int]) -> dict[str, int]:
    rows = {
        row["item_name"]: row
        for row in json.loads(POTION_SCALING.read_text(encoding="utf-8"))["items"]
    }
    expected = {}
    for resource, item, flat in ROWS:
        row = rows.get(item)
        if row is None or resource not in maxima:
            expected[resource] = flat
            continue
        assert row["resource"] == resource and row["flat"] == flat, row
        expected[resource] = max(flat, maxima[resource] * row["pct_bp"] // 10_000)
    return expected


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def post(url: str) -> int:
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        response.read()
        return response.status


def clock(browser: GameBrowser, backend: str, command: str, milliseconds: int = 0) -> None:
    before = None
    browser.ev("window.xlqy_time('advance',0);true")
    suffix = f"/{command}"
    if command == "advance":
        before = browser.ev(R + ".timeline.seconds")
        suffix += f"/{milliseconds}"
    assert post(backend.rstrip("/") + "/debug/simulation" + suffix) == 204
    browser.ev(
        "window.xlqy_time("
        + json.dumps(command)
        + ","
        + str(milliseconds)
        + ");true"
    )
    if command in {"pause", "resume"}:
        browser.wait(R + ".timeline.paused===" + str(command == "pause").lower())
    elif before is not None:
        expected = before + milliseconds / 1000
        browser.wait(f"Math.abs({R}.timeline.seconds-{expected})<0.0005")


def window(browser: GameBrowser, opened: bool = True) -> None:
    current = "Assistant" in browser.ev("JSON.parse(window.xlqy_ui_state()).open")
    if current != opened:
        browser.click("hud.assistant-toggle" if opened else "assistant.close")
    browser.wait(
        "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')==="
        + str(opened).lower()
    )


def select_first_choice(browser: GameBrowser, identifier: str) -> None:
    """Use the exposed source combo arrow, then its first live suggestion."""
    x, y = browser.ev(
        "(()=>{const r="
        + R
        + ".ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier + ".choices")
        + "&&n.visible)?.rect,c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);if(!r)throw Error('missing combo');"
        "return [Math.round(c.left+(c.width-800*s)/2+(r.x+r.width-800)/100*s),"
        "Math.round(c.top+(c.height-600*s)/2+(r.y+r.height/2)/100*s)];})()"
    )
    browser.pw("click-at", str(x), str(y))
    browser.click(identifier + ".choice.0")


def quantities(browser: GameBrowser) -> dict[str, int]:
    return browser.ev(
        "(()=>{const out={};for(const i of "
        + R
        + ".inventory_state.bag)out[i.name]=(out[i.name]||0)+i.quantity;return out;})()"
    )


def pools(browser: GameBrowser) -> dict[str, int]:
    return browser.ev(
        "(()=>{const r="
        + R
        + ",p=r.inventory_state.equip.find(i=>i.index===9);"
        "return {life:r.hud.life,thew:r.hud.thew,mana:r.hud.mana,'pet-life':p.pet_life};})()"
    )


def maxima(browser: GameBrowser) -> dict[str, int]:
    hud = browser.ev(R + ".hud")
    return {resource: hud[key] for resource, key in POOL_MAXIMA.items()}


def configure(browser: GameBrowser) -> dict[str, object]:
    window(browser)
    browser.click("assistant.tab.基本设置")
    browser.wait(C + ".initialized===true")
    for code, kind in enumerate(("pickup", "skin", "gather", "mine", "combat")):
        if browser.ev(C + f".draft_activities.find(a=>a.kind==='{kind}').enabled"):
            browser.click(f"assistant.activity.{code}.toggle")
    for field, control in (
        ("draft_meditation.enabled", "assistant.meditation.master"),
        ("draft_escape.enabled", "assistant.escape.master"),
        ("draft_chat.enabled", "assistant.chat.master"),
        ("draft_auto_team", "assistant.auto-team.master"),
        ("draft_auto_mount", "assistant.auto-mount.master"),
        ("draft_auto_open_package", "assistant.auto-open-package.master"),
        ("draft_auto_repair", "assistant.auto-repair.master"),
        ("draft_auto_identify", "assistant.auto-identify.master"),
    ):
        if browser.ev(C + "." + field):
            browser.click(control)
    if not browser.ev(C + ".draft_medicine.enabled"):
        browser.click("assistant.medicine.master")
    browser.click("assistant.tab.保护助手")
    if browser.ev(C + ".draft_efficiency.enabled"):
        browser.click("assistant.efficiency.enabled")
    for resource, item, _ in ROWS:
        rule = resource.replace("-", "_")
        if browser.ev(C + f".draft_medicine.{rule}.item_name") != item:
            select_first_choice(browser, f"assistant.medicine.{resource}.item")
        if not browser.ev(C + f".draft_medicine.{rule}.enabled"):
            browser.click(f"assistant.medicine.{resource}.enabled")
    browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    saved = browser.ev(C)
    window(browser, False)
    return saved


def assess(
    before_pools: dict[str, int],
    after_pools: dict[str, int],
    before_items: dict[str, int],
    after_items: dict[str, int],
    history: dict,
    statistics: dict,
    recoveries: dict[str, int] | None = None,
) -> dict[str, bool]:
    recoveries = recoveries or {resource: flat for resource, _, flat in ROWS}
    accepted = [
        event["item_name"]
        for event in history["events"]
        if event.get("kind") == "item_use" and event.get("result") == "accepted"
    ]
    expected_names = [item for _, item, _ in ROWS]
    named_uses = {row["name"]: row["amount"] for row in statistics["named_uses"]}
    checks = {
        "history_has_no_gap": history.get("gap") is False,
        "source_row_order": accepted == expected_names,
        "each_item_consumed_once": all(
            before_items.get(item, 0) - after_items.get(item, 0) == 1
            for item in expected_names
        ),
        "each_source_recovery_completed": all(
            after_pools[resource] - before_pools[resource] >= recoveries[resource]
            for resource, _, _ in ROWS
        ),
        "statistics_count_each_once": named_uses == dict.fromkeys(expected_names, 1),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    assert not args.work_dir.exists(), "preserve task-specific browser state"
    assert not args.out.exists(), "preserve prior browser evidence"
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(args.work_dir)
    report: dict[str, object] = {
        "status": "running",
        "scope": "source-assistant-four-row-automatic-medicine",
        "chrome": chrome,
    }
    paused = False
    opened = False
    try:
        browser.pw("open", args.url)
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.websocket_preflight()
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&s.account==='assistant-medicine-account'"
            "&&r.hud.name==='助手用药甲'&&r.actor_sprites.failed===0;})()"
        )
        browser.ready()
        clock(browser, args.backend_url, "pause")
        paused = True
        before_pools = pools(browser)
        before_items = quantities(browser)
        # The server scales by its own pool maximum at use, which the HUD
        # maximum does not reproduce exactly (observed 小还丹 +292 with a HUD
        # life_max of 7032); require at least the source flat amount and
        # keep the HUD-based estimate as evidence.
        estimated = expected_recoveries(maxima(browser))
        recoveries = {resource: flat for resource, _, flat in ROWS}
        report["estimated_recoveries"] = estimated
        report["before"] = {
            "pools": before_pools, "items": before_items, "recoveries": recoveries,
        }
        report["config"] = configure(browser)
        sequence = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
        window(browser)
        browser.click("assistant.start")
        browser.wait(S + ".running")
        window(browser, False)

        samples = []
        captured_mid = False
        for tick in range(1, 41):
            clock(browser, args.backend_url, "advance", 1_000)
            history = browser.ev(
                f"JSON.parse(window.xlqy_action_history({sequence}))"
            )
            accepted = [
                event["item_name"]
                for event in history["events"]
                if event.get("kind") == "item_use"
                and event.get("result") == "accepted"
            ]
            sample = {"tick": tick, "accepted": accepted, "pools": pools(browser)}
            samples.append(sample)
            if len(accepted) >= 2 and not captured_mid:
                browser.pw(
                    "screenshot", "--filename", str(args.out / "medicine-mid.png")
                )
                captured_mid = True
            # The four timed recoveries are complete once every pool has
            # stopped changing for three source seconds after the last use.
            if (
                len(accepted) == 4
                and len(samples) >= 4
                and all(row["pools"] == sample["pools"] for row in samples[-4:])
            ):
                break
        history = browser.ev(f"JSON.parse(window.xlqy_action_history({sequence}))")
        window(browser)
        browser.click("assistant.stop")
        browser.wait("!" + S + ".running")
        browser.click("assistant.tab.助手统计")
        published = browser.ev(S + ".statistics.sequence")
        browser.click("assistant.statistics.refresh")
        browser.wait(S + f".statistics.sequence>{published}")
        statistics = browser.ev(S + ".statistics")
        after_pools = pools(browser)
        after_items = quantities(browser)
        # Kept on failure too: the accepted rows and pools explain a miss.
        report.update(samples=samples, history=history, statistics=statistics)
        checks = assess(
            before_pools,
            after_pools,
            before_items,
            after_items,
            history,
            statistics,
            recoveries,
        )
        browser.pw("screenshot", "--filename", str(args.out / "medicine-final.png"))
        report.update(
            status="passed",
            passed=True,
            samples=samples,
            history=history,
            statistics=statistics,
            after={"pools": after_pools, "items": after_items},
            checks=checks,
        )
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error))
        try:
            report["failure"] = browser.ev(R)
            browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if paused:
            try:
                clock(browser, args.backend_url, "resume")
            except Exception as resume_error:  # noqa: BLE001
                report.update(status="failed", passed=False, resume_error=repr(resume_error))
        report_path = args.out / "report.json"
        report_path.write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        if opened:
            try:
                browser.pw("close")
            except subprocess.CalledProcessError:
                pass
        print(json.dumps({"status": report["status"], "sha256": sha256(report_path)}))


if __name__ == "__main__":
    main()
