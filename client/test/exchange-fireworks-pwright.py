"""Exchange fireworks: 魔魄 / 试炼石 exchanges play `效果/烟花/004-007`.

Source scripts (Usr/GameServer): Task/宝洞/魔魄奖励.txt and
Task/活动/试炼石随机.txt end every reward branch except 试炼石's 1-in-6 声望
with `AddEffect("\\Skill\\效果\\烟花\\00N.txt")`. GmFuncAddEffect sends the
effect with SendSpcEffect to the player and every player in sight.

Three real paths through a production server and the Bevy Web client:

1. 藏仙 dialogue (Talk/杭州城/藏仙.txt 魔魄兑换奖励 → RunTask 魔魄奖励):
   the exchanger draws the firework and a nearby observer draws the same cast.
2. 仙侣助手 自动兑换魔魄 (Assistant.cpp emSwapItem → the same server script).
3. 试炼仙子 dialogue (领取试炼石奖励 → RunTask 试炼石随机).

Proof is the render report: the applied `actor-effect` event, the active
visual and its drawn `vfx.<cast>.*` world visual, sampled every 30 ms in
the page so a short (~1.5 s) firework cannot fall between two polls.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

DAILY_PATH = Path(__file__).with_name("daily-loop-first-pwright.py")
DAILY_SPEC = importlib.util.spec_from_file_location("daily_loop_pwright", DAILY_PATH)
assert DAILY_SPEC is not None and DAILY_SPEC.loader is not None
DAILY = importlib.util.module_from_spec(DAILY_SPEC)
DAILY_SPEC.loader.exec_module(DAILY)

PASSWORD = "dev"
SOUL = ("fireworks-soul-account", "烟花魔魄甲")
OBSERVER = ("fireworks-observer-account", "烟花旁观乙")
TRIAL = ("fireworks-trial-account", "烟花试炼丙")
SOUL_NPC = ("藏仙", (16800, 9136))
TRIAL_NPC = ("试炼仙子", (11299, 10189))
FIREWORKS = {f"效果/烟花/{index:03d}" for index in range(4, 8)}
R = "JSON.parse(window.xlqy_render())"
WAIT_S = 30

SAMPLER = """(()=>{
if (window.__fw) return true;
window.__fw = {casts: {}};
window.__fwTimer = setInterval(() => {
  let r;
  try { r = JSON.parse(window.xlqy_render()); } catch (_) { return; }
  const casts = window.__fw.casts;
  const note = (id, skill) => casts[id] ??= {skill_id: skill, applied: false,
    active: false, stages: [], drawn: []};
  for (const e of r.skill_presentation_events || []) {
    if (e.kind === 'actor-effect' && e.skill_id.startsWith('效果/烟花/')) {
      const c = note(e.cast_id, e.skill_id);
      c.applied_at ??= performance.now();
      c.applied = true; c.actor = e.actor; c.map_id = e.map_id;
    }
  }
  for (const e of r.effects || []) {
    if (!e.skill_id.startsWith('效果/烟花/')) continue;
    const c = note(e.cast_id, e.skill_id);
    c.active = true;
    if (!c.stages.includes(e.stage)) c.stages.push(e.stage);
  }
  for (const key of r.world_visual_keys || []) {
    if (!key.startsWith('vfx.')) continue;
    for (const [id, c] of Object.entries(casts)) {
      if (key.startsWith('vfx.' + id + '.') && !c.drawn.includes(key)) {
        c.drawn.push(key);
        // Applied → first drawn: the whole effect set loads before drawing.
        c.first_drawn_ms ??= Math.round(performance.now() - (c.applied_at ?? 0));
      }
    }
  }
}, 30);
return true;
})()"""


def build_url(options: argparse.Namespace, account: str, character: str) -> str:
    return options.base_url.rstrip("/") + "/?" + urlencode(
        {
            "asset-base": options.asset_base.rstrip("/"),
            "account": account,
            "password": PASSWORD,
            "char": character,
            "debug-simulation": "1",
            "ws-url": options.ws_url,
            "server-http-base": options.backend_url.rstrip("/"),
        }
    )


def render(browser: GameBrowser) -> dict:
    return browser.ev(R)


def enter(browser: GameBrowser, url: str, character: str) -> None:
    browser.pw("open", url)
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r=" + R
        + ";return s.screen==='Game'&&r.hud?.name==="
        + json.dumps(character, ensure_ascii=False) + ";})()"
    )
    browser.activate()
    browser.ready()
    browser.ev(SAMPLER)


def casts(browser: GameBrowser) -> dict:
    return browser.ev("window.__fw.casts")


def quantity(browser: GameBrowser, item: str) -> int:
    return browser.ev(
        R + ".inventory_state.bag.filter(e=>e.name===" + json.dumps(item, ensure_ascii=False)
        + ").reduce((n,e)=>n+e.quantity,0)"
    )


def fame(browser: GameBrowser) -> int:
    return render(browser)["character_state"]["fame"]


def wait_for(predicate, what: str, timeout_s: float = WAIT_S):
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(0.25)
    raise AssertionError(f"timed out waiting for {what}")


def drawn_firework(browser: GameBrowser, known: set[str]) -> tuple[str, dict] | None:
    """A new firework cast that reached the screen (applied, active, drawn)."""
    for cast_id, cast in casts(browser).items():
        if cast_id not in known and cast["applied"] and cast["drawn"]:
            return cast_id, cast
    return None


def click_npc(browser: GameBrowser, name: str, at: tuple[int, int], opened) -> dict:
    browser.activate()
    target = npc_at(render(browser), name, at)
    browser.ev("window.xlqy_cmd(" + json.dumps("clickid " + target["id"]) + ");true")
    wait_for(lambda: opened(render(browser).get("dialogue")), f"{name} dialogue")
    return render(browser)["dialogue"]


def npc_at(view: dict, name: str, at: tuple[int, int]) -> dict:
    matches = [e for e in view["entities"] if e["kind"] == "npc" and e["name"] == name]
    assert matches, f"{name} is not visible"
    return min(
        matches,
        key=lambda e: abs(e["authoritative_world_x"] - at[0])
        + abs(e["authoritative_world_y"] - at[1]),
    )


def finish_dialogue(browser: GameBrowser, actions: list[dict]) -> None:
    for _ in range(40):
        dialogue = render(browser).get("dialogue")
        if dialogue is None:
            return
        if dialogue.get("requires_response") and not dialogue.get("response_pending"):
            DAILY.complete_dialogue(browser, actions)
        time.sleep(0.25)
    browser.ev("window.xlqy_cmd('close');true")


def soul_dialogue(soul: GameBrowser, observer: GameBrowser, actions: list[dict]) -> dict:
    known_soul, known_observer = set(casts(soul)), set(casts(observer))
    before = quantity(soul, "魔魄")
    dialogue = click_npc(
        soul, *SOUL_NPC,
        lambda d: bool(d and d.get("speaker") == SOUL_NPC[0] and d.get("requires_response")),
    )
    DAILY.choose_option(soul, "魔魄兑换奖励。", actions)
    finish_dialogue(soul, actions)
    cast_id, cast = wait_for(lambda: drawn_firework(soul, known_soul), "exchanger firework")
    observer.activate()
    seen = wait_for(lambda: drawn_firework(observer, known_observer), "observer firework")
    soul.activate()
    return {
        "opened": {key: dialogue.get(key) for key in ("speaker", "text", "options")},
        "item_before": before,
        "item_after": quantity(soul, "魔魄"),
        "cast_id": cast_id,
        "exchanger": cast,
        "observer_cast_id": seen[0],
        "observer": seen[1],
    }


def soul_assistant(soul: GameBrowser) -> dict:
    known = set(casts(soul))
    before = quantity(soul, "魔魄")
    soul.activate()
    soul.wait(R + ".assistant_status_ui?.synchronized===true"
              "&&" + R + ".assistant_config_ui?.initialized===true")
    soul.click("hud.assistant-toggle")
    soul.wait(R + ".ui_trace.nodes.some(n=>n.id==='assistant.tab.基本设置'&&n.rect)")
    soul.click("assistant.tab.基本设置")
    soul.wait(R + ".ui_trace.nodes.some(n=>n.id==='assistant.exchange.kind'&&n.rect)")
    soul.click("assistant.exchange.kind")
    soul.wait(R + ".semantic_ids.includes('assistant.exchange.kind.choice.1')")
    soul.click("assistant.exchange.kind.choice.1")
    soul.click("assistant.exchange.start")
    cast_id, cast = wait_for(lambda: drawn_firework(soul, known), "assistant exchange firework", 60)
    wait_for(lambda: quantity(soul, "魔魄") == 0, "assistant consumed 魔魄")
    return {"item_before": before, "item_after": 0, "cast_id": cast_id, "exchanger": cast}


def trial_dialogue(trial: GameBrowser, actions: list[dict]) -> dict:
    attempts = []
    while quantity(trial, "试炼石") > 0:
        known = set(casts(trial))
        stones, fame_before = quantity(trial, "试炼石"), fame(trial)
        click_npc(
            trial, *TRIAL_NPC,
            lambda d: bool(d and d.get("speaker") == TRIAL_NPC[0] and d.get("requires_response")),
        )
        DAILY.choose_option(trial, "领取试炼石奖励", actions, exact=False)
        DAILY.choose_option(trial, "是的，我确定用试炼石兑换随机奖励", actions)
        finish_dialogue(trial, actions)
        wait_for(lambda: quantity(trial, "试炼石") == stones - 1, "试炼石 consumed")
        # 1 in 6 is the source 声望 branch, which has no AddEffect.
        if fame(trial) > fame_before:
            attempts.append({"reward": "fame", "firework": None})
        else:
            cast_id, cast = wait_for(lambda: drawn_firework(trial, known), "trial firework")
            attempts.append({"reward": "exp-or-numen", "cast_id": cast_id, "firework": cast})
            return {"attempts": attempts}
        # SetSpcTime(2) gates the next exchange for two source item ticks.
        time.sleep(3)
    raise AssertionError({"no firework in any 试炼石 exchange": attempts})


def assess(evidence: dict) -> dict[str, bool]:
    dialogue, assistant = evidence["soul_dialogue"], evidence["soul_assistant"]
    trial = evidence["trial"]["attempts"][-1]
    checks = {
        "dialogue_consumed_one_soul": dialogue["item_after"] == dialogue["item_before"] - 1,
        "dialogue_firework_is_source_004_007": dialogue["exchanger"]["skill_id"] in FIREWORKS,
        "dialogue_firework_drawn_for_exchanger": bool(dialogue["exchanger"]["drawn"]),
        "observer_drew_the_same_cast": dialogue["observer_cast_id"] == dialogue["cast_id"]
        and bool(dialogue["observer"]["drawn"]),
        "assistant_firework_is_source_004_007": assistant["exchanger"]["skill_id"] in FIREWORKS,
        "assistant_firework_drawn": bool(assistant["exchanger"]["drawn"]),
        "trial_firework_is_source_004_007": trial["firework"]["skill_id"] in FIREWORKS,
        "trial_firework_drawn": bool(trial["firework"]["drawn"]),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists() and not options.out.exists()
    options.out.mkdir(parents=True)
    roles = {name: GameBrowser(options.work_dir / name) for name in ("soul", "observer", "trial")}
    for browser in roles.values():
        Path(browser.work_dir).mkdir(parents=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    report: dict[str, object] = {"status": "running", "scenario": "exchange-fireworks",
                                 "chrome": chrome}
    actions: list[dict] = []
    evidence: dict[str, object] = {"dialogue_actions": actions}
    opened: list[str] = []
    try:
        enter(roles["observer"], build_url(options, *OBSERVER), OBSERVER[1])
        opened.append("observer")
        enter(roles["soul"], build_url(options, *SOUL), SOUL[1])
        opened.append("soul")
        evidence["soul_dialogue"] = soul_dialogue(roles["soul"], roles["observer"], actions)
        roles["soul"].pw("screenshot", "--filename", str(options.out / "01-soul-dialogue.png"))
        # 魔魄奖励 SetSpcTime(2): the next exchange waits two source ticks.
        time.sleep(3)
        evidence["soul_assistant"] = soul_assistant(roles["soul"])
        roles["soul"].pw("screenshot", "--filename", str(options.out / "02-soul-assistant.png"))
        for name in ("observer", "soul"):
            roles[name].pw("close")
            opened.remove(name)
        enter(roles["trial"], build_url(options, *TRIAL), TRIAL[1])
        opened.append("trial")
        evidence["trial"] = trial_dialogue(roles["trial"], actions)
        roles["trial"].pw("screenshot", "--filename", str(options.out / "03-trial.png"))
        report.update(status="passed", passed=True, checks=assess(evidence), evidence=evidence)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error), evidence=evidence)
        for name in opened:
            try:
                view = render(roles[name])
                report[f"{name}_failure"] = {
                    "casts": casts(roles[name]),
                    "dialogue": view.get("dialogue"),
                    "player": view.get("player"),
                    "chat": view.get("chat"),
                    "events": view.get("skill_presentation_events"),
                }
                roles[name].pw("screenshot", "--filename", str(options.out / f"{name}-failure.png"))
            except RuntimeError as diagnostic_error:
                report[f"{name}_diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        for name in opened:
            try:
                roles[name].pw("close")
            except RuntimeError:
                pass


if __name__ == "__main__":
    main()
