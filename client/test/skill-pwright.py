"""Three-profession original skill lifecycle through visible Pwright input."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser, static_asset_base
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

ACCOUNT = "skill-browser-account"
PASSWORD = "skill-browser-password"
PRIMARY_CHARACTER = "技能甲"
R = "JSON.parse(window.xlqy_render())"
UPGRADE_SKILL = "道家/剑术/001"
SELF_BUFF_SKILL = "道家/剑术/003"
MAX_SKILL = "道家/剑术/005"
UNLEARNED_SKILL = "道家/剑术/004"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build_url(
    base_url: str, backend_url: str, ws_url: str, character: str, asset_base: str = ""
) -> str:
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            # A serve-lib origin provides assets/ when given; the production
            # server serves no static art.
            "asset-base": (asset_base or static_asset_base(backend_url)).rstrip("/"),
            "account": ACCOUNT,
            "password": PASSWORD,
            "char": character,
            "debug-simulation": "1",
            "ws-url": ws_url,
            "server-http-base": backend_url.rstrip("/"),
        }
    )


def post(url: str) -> int:
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        response.read()
        return response.status


def settle(browser: GameBrowser) -> None:
    browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")


def semantic_point(browser: GameBrowser, identifier: str) -> tuple[int, int]:
    return tuple(
        browser.ev(
            "(()=>{let n="
            + R
            + ".ui_trace.nodes.find(n=>n.id==="
            + json.dumps(identifier, ensure_ascii=False)
            + ");if(!n?.visible||!n.rect)throw Error('missing skill control');"
            "let r=n.rect,c=document.querySelector('#game').getBoundingClientRect(),"
            "s=Math.min(c.width/800,c.height/600);return ["
            "Math.round(c.left+(c.width-800*s)/2+(r.x+r.width/2)/100*s),"
            "Math.round(c.top+(c.height-600*s)/2+(r.y+r.height/2)/100*s)];})()"
        )
    )


def pointer(
    browser: GameBrowser,
    identifier: str,
    actions: list[dict],
    action: str = "click",
    session: str = "",
) -> None:
    x, y = semantic_point(browser, identifier)
    browser.pw("hover-at", str(x), str(y))
    settle(browser)
    if action != "hover":
        browser.pw(
            "click-at",
            str(x),
            str(y),
            "--button",
            "right" if action == "right-click" else "left",
        )
        settle(browser)
    actions.append(
        {
            "driver": "real-pointer",
            "session": session,
            "target": identifier,
            "action": action,
        }
    )


def tooltip_lines(browser: GameBrowser) -> list[str]:
    return browser.ev(
        R
        + ".ui_trace.nodes.filter(n=>n.id.startsWith('skills.tooltip.line.'))"
        ".map(n=>n.components?.text_value).filter(Boolean)"
    )


def wait_tooltip(
    browser: GameBrowser, name: str, expected: list[str], absent: list[str] | None = None
) -> None:
    absent = absent or []
    browser.wait(
        "(()=>{const n="
        + R
        + ".ui_trace.nodes,l=n.filter(n=>n.id.startsWith('skills.tooltip.line.'))"
        ".map(n=>n.components?.text_value).filter(Boolean);return "
        "n.some(n=>n.id==='skills.tooltip')&&l.includes("
        + json.dumps(name, ensure_ascii=False)
        + ")&&"
        + json.dumps(expected, ensure_ascii=False)
        + ".every(v=>l.includes(v))&&"
        + json.dumps(absent, ensure_ascii=False)
        + ".every(v=>!l.includes(v));})()"
    )


def skill_window(browser: GameBrowser) -> dict:
    return browser.ev(R + ".window.skill")


def tab_captions(browser: GameBrowser) -> list[str]:
    """Painted `名称(点数)` tab captions (KmMySkill::TotalPoint)."""
    return browser.ev(
        "[0,1,2,3].map(i=>"
        + R
        + ".ui_trace.nodes.find(n=>n.id==='skills.tab.'+i+'.label')?.components?.text_value)"
    )


def start_flash_sampler(browser: GameBrowser, skill_id: str, seconds: float) -> None:
    """Record the 间隔进度 strip frame over `skill_id`'s icon on every frame."""
    browser.ev(
        "(()=>{const id='skills.cooldown.'+"
        + json.dumps(skill_id, ensure_ascii=False)
        + ",end=performance.now()+"
        + str(int(seconds * 1000))
        + ";window.__skillFlash={done:false,frames:[]};const tick=()=>{"
        "const n=" + R + ".ui_trace.nodes.find(n=>n.id===id),"
        "u=n?.paint?.find(p=>p.kind==='image')?.asset_id??null,"
        "m=u&&u.match(/_f(\\d{3})\\.png/);"
        "window.__skillFlash.frames.push(m?Number(m[1]):null);"
        "if(performance.now()<end)requestAnimationFrame(tick);"
        "else window.__skillFlash.done=true;};requestAnimationFrame(tick);return true;})()"
    )


def flash_frames(browser: GameBrowser) -> list[int | None]:
    browser.wait("window.__skillFlash?.done===true")
    return browser.ev("window.__skillFlash.frames")


def wait_skill(browser: GameBrowser, expression: str) -> None:
    browser.wait("(()=>{const skill=" + R + ".window.skill;return skill&&(" + expression + ");})()")


def overflow(view: dict) -> list[str]:
    failures = []
    for node in view.get("ui_trace", {}).get("nodes", []):
        size = node.get("components", {}).get("text_layout_size")
        rect = node.get("rect")
        if (
            node.get("visible")
            and node.get("components", {}).get("text_present")
            and size
            and rect
            and (size[0] > rect["width"] or size[1] > rect["height"])
        ):
            failures.append(node["id"])
    return failures


def sprite_gate(view: dict) -> dict:
    gate = {
        "player": view["player"]["sprite_drawn"],
        "map": view["map"]["ready"],
        "map_failed": view["map"]["textures"]["failed"],
        "actors": view["actor_sprites"],
        "unavailable": [
            {"id": entity["id"], "name": entity["name"]}
            for entity in view["entities"]
            if not entity["has_sprite"] or entity["rendered_as"] != "sprite"
        ],
    }
    assert gate["player"] and gate["map"] and gate["map_failed"] == 0, gate
    assert gate["actors"]["failed"] == 0 and not gate["unavailable"], gate
    return gate


def checkpoint(
    browser: GameBrowser,
    output: Path,
    identifier: str,
    title: str,
    session: str,
    evidence: dict,
) -> dict:
    settle(browser)
    view = browser.ev(R)
    path = output / f"{identifier}.png"
    browser.pw("screenshot", "--filename", str(path))
    row = {
        "id": identifier,
        "title": title,
        "session": session,
        "screenshot": {"file": path.name, "sha256": sha256(path)},
        "skill": view.get("window", {}).get("skill"),
        "presentations": view["skill_presentation_events"],
        "effects": view["status_effects"]["effects"],
        "semantic_ids": [
            entry
            for entry in view["semantic_ids"]
            if entry.startswith(("skills.", "cursor.", "hud.quick-skill."))
            or entry == "window.Skill.close"
        ],
        "tooltip": tooltip_lines(browser),
        "overflow": overflow(view),
    }
    evidence["checkpoints"].append(row)
    return view


def assess(evidence: dict) -> dict[str, bool]:
    checkpoints = {row["id"]: row for row in evidence["checkpoints"]}
    actions = evidence["actions"]
    reconnected = checkpoints["09-reconnected-durable-only"]
    flash = [frame for frame in evidence.get("upgrade_flash_frames", []) if frame is not None]
    initial_counts = evidence.get("tab_counts_initial", {})
    upgraded_counts = evidence.get("tab_counts_upgraded", {})
    checks = {
        # Tab captions are `名称(点数)` and follow every authoritative upgrade.
        "tab_counts_shown": initial_counts.get("captions", [None] * 4)[:3]
        == ["咒术(2)", "符术(3)", "剑术(12)"]
        and initial_counts.get("captions", [None] * 4)[3]
        == f"生活({initial_counts.get('tab_points', [0] * 4)[3]})",
        "tab_counts_follow_upgrade": upgraded_counts.get("captions", [None] * 3)[2]
        == "剑术(13)",
        # The upgraded icon plays 间隔进度.Img frames 31.. once, advancing.
        "upgrade_flash_advances": len(set(flash)) >= 5
        and all(31 <= frame < 56 for frame in flash)
        and flash == sorted(flash)
        and evidence.get("upgrade_flash_frames", [0])[-1] is None,
        "all_four_taoist_tabs": all(
            identifier in checkpoints
            for identifier in ("00-page-a-initial", "01-page-b", "02-page-c", "03-page-life")
        ),
        "all_three_professions": all(
            identifier in checkpoints
            for identifier in ("00-buddhist-wudao", "00-scholar-fire", "00-page-a-initial")
        ),
        "learned_level_zero_allocation": "00-scholar-point-from-zero" in checkpoints
        and any(
            row["target"] == "skills.icon.儒家/火系/015" and row["action"] == "right-click"
            for row in actions
        ),
        "max_and_unlearned_rejections": "04-max-level-rejected" in checkpoints
        and "05-unlearned-rejected" in checkpoints,
        "unlearned_click_notice_in_message_box": "05-unlearned-notice" in checkpoints
        and any(
            row["id"] == "modal"
            and row["rect"] == {"x": 24000, "y": 18000, "width": 31700, "height": 15700}
            for row in evidence.get("unlearned_notice_modal", [])
        )
        and not any(row["id"] == "modal.input" for row in evidence.get("unlearned_notice_modal", [])),
        "all_tooltip_branches": all(
            identifier in checkpoints
            for identifier in (
                "04-max-level-hover",
                "05-unlearned-hover",
                "06-attack-hover",
                "07-enhance-hover",
            )
        ),
        "real_hud_open_close_four_sessions": sum(
            row["target"] == "hud.action.skill" for row in actions
        )
        == 4
        and sum(row["target"] == "window.Skill.close" for row in actions) == 4,
        "real_pointer_tabs": all(
            any(row["target"] == f"skills.tab.{index}" for row in actions)
            for index in range(4)
        ),
        "upgrade_pick_and_quick_assign": "06-upgrade-authoritative" in checkpoints
        and "06-picked-skill" in checkpoints
        and "06-assigned-quick-slot" in checkpoints
        and any(row["target"] == "hud.quick-skill.2" for row in actions),
        "buff_uses_quickbar": any(
            row["target"] == "F2" and row["action"] == "press" for row in actions
        ),
        "cast_prepare_and_release": "07-cast-preparing" in checkpoints
        and "08-cast-released" in checkpoints,
        "reconnect_durable_only": reconnected["skill"]["fight_points"] == 9
        and next(
            row["level"]
            for row in reconnected["skill"]["skills"]
            if row["skill_id"] == UPGRADE_SKILL
        )
        == 2
        and not any(
            row["skill_id"] == SELF_BUFF_SKILL
            and row["kind"] in {"preparing", "released"}
            for row in reconnected["presentations"]
        ),
        "original_controls_present": any(
            all(
                identifier in row["semantic_ids"]
                for identifier in (
                    "skills.tabs",
                    "skills.tab.0",
                    "skills.tab.1",
                    "skills.tab.2",
                    "skills.tab.3",
                    "skills.fight-points",
                    "skills.life-points",
                    "window.Skill.close",
                )
            )
            for row in checkpoints.values()
        ),
        "real_pointer_only": actions
        and all(row["driver"] in {"real-pointer", "real-keyboard"} for row in actions),
        "assets_and_layout_healthy": all(
            gate["player"]
            and gate["map"]
            and gate["map_failed"] == 0
            and gate["actors"]["failed"] == 0
            and not gate["unavailable"]
            for gate in evidence["sprite_gates"]
        )
        and all(not row["overflow"] for row in checkpoints.values()),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", default="")
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "preserve prior Pwright state"
    assert not options.out.exists(), "preserve prior skill evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    evidence: dict[str, object] = {
        "status": "running",
        "scenario": "three-profession-original-skill-pwright-flatbuffers",
        "chrome": chrome,
        "actions": [],
        "checkpoints": [],
        "sprite_gates": [],
        "sessions": [],
    }
    opened = False
    server_paused = False

    def open_player(session: str, character: str) -> None:
        nonlocal opened
        if opened:
            browser.pw("close")
            opened = False
        url = build_url(
            options.base_url, options.backend_url, options.ws_url, character, options.asset_base
        )
        browser.pw("open", url)
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&r.player.name==="
            + json.dumps(character, ensure_ascii=False)
            + "&&r.player.sprite_drawn;})()"
        )
        browser.ready()
        browser.ev("window.xlqy_debug?.(true);true")
        evidence["sprite_gates"].append(sprite_gate(browser.ev(R)))
        evidence["sessions"].append({"label": session, "character": character, "url": url})

    try:
        # Arrange/Act: preview two other professions, including a learned level
        # zero skill that must consume one authoritative point on right-click.
        previews = (
            {
                "character": "技能释",
                "session": "buddhist-preview",
                "profession": "释家",
                "tabs": ["武道", "禅宗", "密宗", "生活"],
                "skill": "释家/武道/001",
                "checkpoint": "00-buddhist-wudao",
            },
            {
                "character": "技能儒",
                "session": "scholar-preview",
                "profession": "儒家",
                "tabs": ["火系", "电系", "冰系", "生活"],
                "skill": "儒家/火系/015",
                "checkpoint": "00-scholar-fire",
            },
        )
        for preview in previews:
            open_player(preview["session"], preview["character"])
            pointer(browser, "hud.action.skill", evidence["actions"], session=preview["session"])
            wait_skill(
                browser,
                "skill.profession==="
                + json.dumps(preview["profession"], ensure_ascii=False)
                + "&&JSON.stringify(skill.tabs)===JSON.stringify("
                + json.dumps(preview["tabs"], ensure_ascii=False)
                + ")&&skill.skills.some(row=>row.skill_id==="
                + json.dumps(preview["skill"], ensure_ascii=False)
                + "&&row.learned)",
            )
            pointer(
                browser,
                "skills.icon." + preview["skill"],
                evidence["actions"],
                action="hover",
                session=preview["session"],
            )
            checkpoint(
                browser,
                options.out,
                preview["checkpoint"],
                preview["profession"] + "原版技能页",
                preview["session"],
                evidence,
            )
            if preview["profession"] == "儒家":
                pointer(
                    browser,
                    "skills.icon." + preview["skill"],
                    evidence["actions"],
                    action="right-click",
                    session=preview["session"],
                )
                wait_skill(
                    browser,
                    "skill.skills.find(row=>row.skill_id==='儒家/火系/015').level===1"
                    "&&skill.fight_points===2",
                )
                checkpoint(
                    browser,
                    options.out,
                    "00-scholar-point-from-zero",
                    "儒家零级已学技能升级",
                    preview["session"],
                    evidence,
                )
            pointer(
                browser,
                "window.Skill.close",
                evidence["actions"],
                session=preview["session"],
            )

        # Taoist source page: all four tabs and every tooltip/rejection branch.
        open_player("primary", PRIMARY_CHARACTER)
        assert post(options.backend_url.rstrip("/") + "/debug/simulation/pause") == 204
        server_paused = True
        pointer(browser, "hud.action.skill", evidence["actions"], session="primary")
        wait_skill(browser, "skill.page===0&&skill.fight_points===10")
        pointer(browser, "skills.tab.0", evidence["actions"], session="primary")
        wait_skill(
            browser,
            "JSON.stringify(skill.tabs)===JSON.stringify(['咒术','符术','剑术','生活'])",
        )
        # KmMySkill::TotalPoint: each tab shows the levels invested in it.
        wait_skill(browser, "JSON.stringify(skill.tab_points.slice(0,3))==='[2,3,12]'")
        initial = skill_window(browser)
        evidence["tab_counts_initial"] = {
            "tab_points": initial["tab_points"],
            "captions": tab_captions(browser),
        }
        checkpoint(browser, options.out, "00-page-a-initial", "道家咒术", "primary", evidence)
        for page, identifier, title in (
            (1, "01-page-b", "道家符术"),
            (2, "02-page-c", "道家剑术"),
            (3, "03-page-life", "生活技能"),
        ):
            pointer(browser, f"skills.tab.{page}", evidence["actions"], session="primary")
            wait_skill(browser, f"skill.page==={page}")
            checkpoint(browser, options.out, identifier, title, "primary", evidence)
        pointer(browser, "skills.tab.2", evidence["actions"], session="primary")
        wait_skill(browser, "skill.page===2")

        pointer(browser, "skills.icon." + MAX_SKILL, evidence["actions"], "hover", "primary")
        wait_tooltip(
            browser,
            "朱雀炎",
            ["提升火属性法术伤害", "等级 10/10", "每次消耗法力 508", "增加火攻 75"],
            ["下级简介"],
        )
        checkpoint(browser, options.out, "04-max-level-hover", "满级技能悬停", "primary", evidence)
        pointer(browser, "skills.icon." + MAX_SKILL, evidence["actions"], "right-click", "primary")
        wait_skill(
            browser,
            "skill.skills.find(row=>row.skill_id==='道家/剑术/005').level===10"
            "&&skill.fight_points===10",
        )
        checkpoint(browser, options.out, "04-max-level-rejected", "满级升级拒绝", "primary", evidence)

        pointer(browser, "skills.icon." + UNLEARNED_SKILL, evidence["actions"], "hover", "primary")
        wait_tooltip(browser, "灵水诀", ["永久增加法力最大值"], ["等级 0/10", "下级简介"])
        checkpoint(browser, options.out, "05-unlearned-hover", "未学技能悬停", "primary", evidence)
        pointer(
            browser,
            "skills.icon." + UNLEARNED_SKILL,
            evidence["actions"],
            "right-click",
            "primary",
        )
        wait_skill(
            browser,
            "skill.skills.find(row=>row.skill_id==='道家/剑术/004').learned===false"
            "&&skill.fight_points===10",
        )
        checkpoint(browser, options.out, "05-unlearned-rejected", "未学升级拒绝", "primary", evidence)
        # KmMySkill::OnMouseDown: a left click on an unlearned skill raises a
        # ShowMessage notice in KmMessageBox (Skill.cpp:135-139).
        pointer(browser, "skills.icon." + UNLEARNED_SKILL, evidence["actions"], session="primary")
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).modal==='Notice:"
            '此技能没有学会，战斗技能找职业传功长老学习，生活技能找生活技能指导员学习。\''
        )
        settle(browser)
        evidence["unlearned_notice_modal"] = browser.ev(
            R + ".ui_trace.nodes.filter(n=>n.id==='modal'||n.id.startsWith('modal.'))"
            ".map(n=>({id:n.id,rect:n.rect}))"
        )
        checkpoint(browser, options.out, "05-unlearned-notice", "未学技能左键提示", "primary", evidence)
        pointer(browser, "modal.confirm", evidence["actions"], session="primary")
        browser.wait("JSON.parse(window.xlqy_ui_state()).modal==null")

        pointer(browser, "skills.icon." + UPGRADE_SKILL, evidence["actions"], "hover", "primary")
        wait_tooltip(
            browser,
            "索命一剑",
            [
                "单体攻击",
                "等级 1/10",
                "每次消耗法力 7",
                "施法间隔时间 3秒",
                "增加法攻 14",
                "下级简介",
                "每次消耗法力 30",
                "增加法攻 20",
            ],
            # ShowNext comments out its 加点需要等级/点数 lines (Skill.cpp:421-442).
            ["加点需要等级 16"],
        )
        checkpoint(browser, options.out, "06-attack-hover", "攻击技能悬停", "primary", evidence)
        start_flash_sampler(browser, UPGRADE_SKILL, 2.5)
        pointer(
            browser,
            "skills.icon." + UPGRADE_SKILL,
            evidence["actions"],
            "right-click",
            "primary",
        )
        wait_skill(
            browser,
            "skill.skills.find(row=>row.skill_id==='道家/剑术/001').level===2"
            "&&skill.fight_points===9&&skill.tab_points[2]===13",
        )
        evidence["upgrade_flash_frames"] = flash_frames(browser)
        evidence["tab_counts_upgraded"] = {
            "tab_points": skill_window(browser)["tab_points"],
            "captions": tab_captions(browser),
        }
        checkpoint(
            browser,
            options.out,
            "06-upgrade-authoritative",
            "权威升级",
            "primary",
            evidence,
        )
        pointer(browser, "skills.icon." + UPGRADE_SKILL, evidence["actions"], session="primary")
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).picked_skill==="
            + json.dumps(UPGRADE_SKILL, ensure_ascii=False)
        )
        checkpoint(browser, options.out, "06-picked-skill", "拿起技能", "primary", evidence)
        pointer(browser, "hud.quick-skill.2", evidence["actions"], session="primary")
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).picked_skill==null&&"
            + R
            + ".hud.quick_skill_ids[2]==="
            + json.dumps(UPGRADE_SKILL, ensure_ascii=False)
        )
        checkpoint(browser, options.out, "06-assigned-quick-slot", "技能放入 F3", "primary", evidence)

        pointer(browser, "skills.icon." + SELF_BUFF_SKILL, evidence["actions"], "hover", "primary")
        wait_tooltip(
            browser,
            "青龙气",
            [
                "提升电属性法术伤害",
                "等级 1/10",
                "每次消耗法力 23",
                "施法准备时间 1秒",
                "施法间隔时间 30秒",
                "法术持续时间 600秒",
                "增加电攻 2",
                "下级简介",
            ],
        )
        checkpoint(browser, options.out, "07-enhance-hover", "自体增益悬停", "primary", evidence)
        # KmGame::OnKeyDown F2 -> UseQuickSkill(1) casts (GameMain.cpp:501).
        # A left click on the slot picks the skill up instead
        # (KmStatus::SkillMouseDown -> SwapSkill, Status.cpp:462-488).
        browser.pw("press", "F2")
        settle(browser)
        evidence["actions"].append(
            {"driver": "real-keyboard", "session": "primary", "target": "F2", "action": "press"}
        )
        browser.wait(
            R
            + ".skill_presentation_events.some(e=>e.skill_id==='道家/剑术/003'"
            "&&e.kind==='preparing')"
        )
        checkpoint(browser, options.out, "07-cast-preparing", "自体增益准备", "primary", evidence)
        assert post(options.backend_url.rstrip("/") + "/debug/simulation/advance/1000") == 204
        browser.wait(
            R
            + ".skill_presentation_events.some(e=>e.skill_id==='道家/剑术/003'"
            "&&(e.kind==='released'||e.kind==='actor-effect'))"
        )
        checkpoint(browser, options.out, "08-cast-released", "自体增益释放", "primary", evidence)
        pointer(browser, "window.Skill.close", evidence["actions"], session="primary")

        # A new renderer keeps durable level/points but never replays local
        # preparing/released presentation events from the previous connection.
        open_player("reconnected", PRIMARY_CHARACTER)
        pointer(browser, "hud.action.skill", evidence["actions"], session="reconnected")
        pointer(browser, "skills.tab.2", evidence["actions"], session="reconnected")
        wait_skill(
            browser,
            "skill.page===2&&skill.fight_points===9"
            "&&skill.skills.find(row=>row.skill_id==='道家/剑术/001').level===2",
        )
        presentations = browser.ev(R + ".skill_presentation_events")
        assert not any(
            row["skill_id"] == SELF_BUFF_SKILL
            and row["kind"] in {"preparing", "released"}
            for row in presentations
        ), presentations
        checkpoint(
            browser,
            options.out,
            "09-reconnected-durable-only",
            "重连只恢复持久技能状态",
            "reconnected",
            evidence,
        )
        pointer(browser, "window.Skill.close", evidence["actions"], session="reconnected")
        evidence["checks"] = assess(evidence)
        evidence["status"] = "passed"
    except Exception as error:
        evidence["status"] = "failed"
        evidence["error"] = repr(error)
        try:
            evidence["failure"] = {
                "session": browser.ev("JSON.parse(window.xlqy_session_state())"),
                "render": browser.ev(R),
                "ui": browser.ev("JSON.parse(window.xlqy_ui_state())"),
            }
            checkpoint(browser, options.out, "failure", "失败诊断", "failure", evidence)
        except Exception as diagnostic_error:  # noqa: BLE001
            evidence["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if server_paused:
            try:
                post(options.backend_url.rstrip("/") + "/debug/simulation/resume")
            except Exception as resume_error:  # noqa: BLE001
                evidence["resume_error"] = repr(resume_error)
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
