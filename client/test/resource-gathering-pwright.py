"""Pwright/CDP E2E for the declarative gathering level-gate world."""

import argparse
import json
import os
import subprocess
from pathlib import Path
from urllib.parse import urlencode, urlsplit, urlunsplit
from gameplay_browser.driver import E2E_CHROME, DEFAULT_CDP_ENDPOINT  # noqa: E402


CASES = [
    {
        "id": "eligible-boundary",
        "account": "gather-eligible-account",
        "character": "采集合格甲",
        "level": 20,
        "map": "仙霞岭秘道",
        "resource": "二级药草",
        "target": [9824, 8368],
        "expected": [1, "preparing"],
    },
    {
        "id": "character-level-ignored",
        "account": "gather-level-low-account",
        "character": "人物不足乙",
        "level": 19,
        "map": "仙霞岭秘道",
        "resource": "二级药草",
        "target": [23200, 7312],
        # The character level no longer matters (owner decision 2026-12-13).
        "expected": [1, "preparing"],
    },
    {
        "id": "life-skill-level-too-low",
        "account": "gather-skill-level-low-account",
        "character": "技能不足丙",
        "level": 20,
        "map": "仙霞岭秘道",
        "resource": "二级药草",
        "target": [10144, 1200],
        "expected": [2, "life-skill-level-too-low"],
    },
    {
        "id": "life-skill-not-learned",
        "account": "gather-unlearned-account",
        "character": "未学采集丁",
        "level": 20,
        "map": "仙霞岭秘道",
        "resource": "二级药草",
        "target": [12704, 8784],
        "expected": [2, "life-skill-not-learned"],
    },
    {
        "id": "lotus-source-render-and-gather",
        "account": "gather-lotus-account",
        "character": "莲花采集戊",
        "level": 1,
        "map": "杭州城",
        "resource": "莲花",
        "target": [4704, 14800],
        "expected": [1, "preparing"],
    },
]


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--url", required=True)
    parser.add_argument("--password", default="dev")
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--server-base", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    assert not options.out.exists(), "preserve old evidence"
    options.work_dir.mkdir(parents=True, exist_ok=True)
    options.out.parent.mkdir(parents=True, exist_ok=True)

    def run(*command: str) -> str:
        return subprocess.run(
            [*command],
            cwd=options.work_dir,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()

    def pw(*command: str) -> str:
        return run("pwright", "--cdp", DEFAULT_CDP_ENDPOINT, *command)

    def evaluate(expression: str):
        return json.loads(pw("eval", expression))

    def wait(expression: str, timeout: str = "30000") -> None:
        pw("wait-until", expression, "--timeout", timeout)

    def player_url(case: dict) -> str:
        parsed = urlsplit(options.url)
        query = urlencode(
            {
                "account": case["account"],
                "password": options.password,
                "char": case["character"],
                "debug-simulation": "1",
                # The chat lines below are the Chinese ones.
                "locale": "zh",
                "asset-base": (os.environ.get("XLQY_STATIC_ASSET_BASE") or options.server_base).rstrip("/"),
                "ws-url": options.ws_url,
                "server-http-base": options.server_base,
            }
        )
        return urlunsplit((parsed.scheme, parsed.netloc, parsed.path, query, parsed.fragment))

    def server_clock(command: str, milliseconds: int = 0) -> None:
        suffix = f"/advance/{milliseconds}" if command == "advance" else f"/{command}"
        run(
            "curl",
            "-fsS",
            "-X",
            "POST",
            f"{options.server_base}/debug/simulation{suffix}",
            "-o",
            "/dev/null",
        )

    def clock(command: str, milliseconds: int = 0) -> None:
        before = None
        if command == "advance":
            before = evaluate("JSON.parse(window.xlqy_render()).timeline.seconds")
        evaluate("window.xlqy_time('advance',0);true")
        server_clock(command, milliseconds)
        evaluate(f"window.xlqy_time({json.dumps(command)},{milliseconds});true")
        if command in {"pause", "resume"}:
            expected = "true" if command == "pause" else "false"
            wait(f"JSON.parse(window.xlqy_render()).timeline.paused==={expected}")
        elif before is not None:
            expected = before + milliseconds / 1000
            wait(
                "Math.abs(JSON.parse(window.xlqy_render()).timeline.seconds-"
                f"{expected})<0.0005"
            )

    def entity_expression(case: dict) -> str:
        return (
            "JSON.parse(window.xlqy_render()).entities.find(e=>"
            f"e.name==={json.dumps(case['resource'])}"
            f"&&e.world_x==={case['target'][0]}&&e.world_y==={case['target'][1]})"
        )

    def click_entity(case: dict) -> dict:
        entity = entity_expression(case)
        point = evaluate(
            "(() => {"
            f"const e={entity};"
            "if(!e)throw Error('missing resource');"
            "const b=document.querySelector('#game').getBoundingClientRect();"
            "const s=Math.min(b.width/800,b.height/600);"
            "return {id:e.id,x:Math.round(b.left+(b.width-800*s)/2+(400+e.screen_x)*s),"
            "y:Math.round(b.top+(b.height-600*s)/2+(300+e.screen_y)*s)};"
            "})()"
        )
        pw("hover-at", str(point["x"]), str(point["y"]))
        evaluate(
            "new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve(true))))"
        )
        pw("click-at", str(point["x"]), str(point["y"]))
        return point

    def wait_gather_system_line(action: dict) -> dict:
        # SendSpcExploreItem: a reward reaches the bag through SendSpcGetItem,
        # whose RecvSpcGetItem line is 「你得到了%s，数量：%d」 (GameClient
        # GameMain.cpp:2347-2352); a miss says
        # 您什么也没有找到 (GameServer GameMain.cpp:15955).
        if action["result_code"] == 3:
            text = f"你得到了{action['item_name']}，数量：1"
        else:
            text = "您什么也没有找到"
        line = (
            "JSON.parse(window.xlqy_render()).chat.find(l=>l.channel===6"
            f"&&l.text==={json.dumps(text)})"
        )
        wait(f"Boolean({line})", "10000")
        return evaluate(line)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    report = {"status": "running", "suite": "resources/gathering-level-gates", "cases": []}

    try:
        for case in CASES:
            case_report = {"id": case["id"], "status": "running"}
            paused = False
            try:
                pw("open", player_url(case))
                entity = entity_expression(case)
                wait(
                    "(() => {const r=JSON.parse(window.xlqy_render());"
                    f"const e={entity};"
                    f"return r.hud?.name==={json.dumps(case['character'])}"
                    f"&&r.hud?.level==={case['level']}&&r.hud?.map==={json.dumps(case['map'])}"
                    "&&r.frame_rendered===true&&r.map?.ready===true"
                    "&&r.map.background?.failed===0&&r.map.textures?.failed===0"
                    "&&r.player?.sprite_drawn===true&&e?.has_sprite===true"
                    "&&e?.rendered_as==='sprite'&&Boolean(e?.frame_url)"
                    "&&r.actor_sprites?.failed===0&&r.actor_sprites?.loading===0"
                    "&&r.actor_sprites?.not_loaded===0;})()",
                    "120000",
                )
                clock("pause")
                paused = True
                before = evaluate(
                    "(() => {const r=JSON.parse(window.xlqy_render());"
                    f"return {{hud:r.hud,player:r.player,resource:{entity},"
                    "timeline:r.timeline,last_action_seq:r.last_action_seq,"
                    "assistant_running:r.assistant_status_ui?.running===true};})()"
                )
                assert before["assistant_running"] is False
                assert abs(before["resource"]["screen_x"]) == 64
                assert before["resource"]["screen_y"] == 0
                pointer = click_entity(case)
                wait(
                    "JSON.parse(window.xlqy_render()).last_action_seq>"
                    + str(before["last_action_seq"])
                )
                after = evaluate(
                    "(() => {const r=JSON.parse(window.xlqy_render());"
                    "return {player:r.player,last_action:r.last_action,"
                    "last_action_seq:r.last_action_seq,cast:r.cast_preparation};})()"
                )
                expected_result, expected_reason = case["expected"]
                action = after["last_action"]
                assert action["kind_code"] == 3
                assert action["result_code"] == expected_result
                assert action["target_id"] == before["resource"]["id"]
                assert action["reason"] == expected_reason
                assert after["player"]["confirmed"] == before["player"]["confirmed"]
                assert after["player"]["moving"] is False

                completed = None
                if expected_result == 1:
                    assert after["cast"]["skill_id"] == "生活/采集"
                    assert after["cast"]["duration_ms"] == 5000
                    assert after["cast"]["actor_action"] == "采集"
                    assert after["player"]["action"] == "采集"
                    assert after["player"]["action_phase"] == "resource-loop"
                    clock("advance", 5000)
                    wait(
                        "(() => {const r=JSON.parse(window.xlqy_render());"
                        f"return r.last_action_seq>{after['last_action_seq']}"
                        "&&[3,4].includes(r.last_action?.result_code)"
                        f"&&r.last_action?.target_id==={json.dumps(before['resource']['id'])}"
                        "&&r.cast_preparation===null;})()"
                    )
                    completed = evaluate(
                        "(() => {const r=JSON.parse(window.xlqy_render());"
                        "return {player:r.player,last_action:r.last_action,"
                        "last_action_seq:r.last_action_seq,cast:r.cast_preparation};})()"
                    )
                    completed["system_line"] = wait_gather_system_line(completed["last_action"])

                screenshot = options.out.parent / f"{case['id']}.png"
                pw("screenshot", "--filename", str(screenshot))
                case_report.update(
                    status="passed",
                    before=before,
                    pointer=pointer,
                    after=after,
                    completed=completed,
                    screenshot=str(screenshot),
                )
            except Exception as error:
                case_report.update(status="failed", error=str(error))
                try:
                    case_report["failure"] = evaluate(
                        "(() => {const r=JSON.parse(window.xlqy_render());"
                        "return {hud:r.hud,player:r.player,entities:r.entities,"
                        "actors:r.actor_sprites,last:r.last_action,cast:r.cast_preparation,"
                        "chat:r.chat};})()"
                    )
                except Exception:
                    pass
                raise
            finally:
                if paused:
                    try:
                        clock("resume")
                    except Exception as error:
                        case_report["resume_error"] = str(error)
                report["cases"].append(case_report)
                try:
                    pw("close")
                except Exception:
                    pass
        report["status"] = "passed"
    except Exception:
        report["status"] = "failed"
        raise
    finally:
        options.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        print(
            json.dumps(
                {
                    "status": report["status"],
                    "cases": [{"id": case["id"], "status": case["status"]} for case in report["cases"]],
                },
                ensure_ascii=False,
            )
        )


if __name__ == "__main__":
    main()
