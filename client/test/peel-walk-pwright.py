"""剥取 a distant corpse: one real click walks to it and peels, never 距离太远.

Source: KmGame::OnMouseDown sets m_Spc.m_Object to the clicked corpse
(GameClient GameMain.cpp:688) and the hero follows it (blade2 KmNpc.cpp:
1066-1087); KmGame::PeelNpc acts only inside GetDistance <= 100
(GameMain.cpp:4256-4282). The remake walks there and then sends the peel.
"""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser, static_asset_base
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

ACCOUNT = "showcase-warrior-male-acct"
PASSWORD = "resource-interruption-password"
CHARACTER = "资源武男"
MAP = "天乾"
R = "JSON.parse(window.xlqy_render())"
TARGET = "entity/npc-spawn/debug-resource-showcase/peel/000"
# The showcase spawns 64 units right of the requested point; ask for a point
# 192 further so the corpse starts 256 units away, far outside the 100 shell.
EXTRA_OFFSET = 192


def build_url(base_url: str, backend_url: str, ws_url: str) -> str:
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            "asset-base": static_asset_base(backend_url),
            "account": ACCOUNT,
            "password": PASSWORD,
            "char": CHARACTER,
            "debug-simulation": "1",
            "ws-url": ws_url,
            "server-http-base": backend_url.rstrip("/"),
        }
    )


def request(url: str, method: str = "POST") -> int:
    with urlopen(Request(url, method=method), timeout=30) as response:
        response.read()
        return response.status


def settle(browser: GameBrowser) -> None:
    browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")


def clock_advance(browser: GameBrowser, backend_url: str, milliseconds: int) -> None:
    before = browser.ev(R + ".timeline.seconds")
    browser.ev("window.xlqy_time('advance',0);true")
    assert request(backend_url.rstrip("/") + f"/debug/simulation/advance/{milliseconds}") == 204
    browser.ev(f"window.xlqy_time('advance',{milliseconds});true")
    expected = before + milliseconds / 1000
    browser.wait(f"Math.abs({R}.timeline.seconds-{expected})<0.0005")
    settle(browser)


def canvas_point(browser: GameBrowser, logical_x: float, logical_y: float) -> tuple[int, int]:
    return tuple(
        browser.ev(
            "(()=>{const c=document.querySelector('#game').getBoundingClientRect(),"
            "s=Math.min(c.width/800,c.height/600);return ["
            f"Math.round(c.left+(c.width-800*s)/2+{logical_x}*s),"
            f"Math.round(c.top+(c.height-600*s)/2+{logical_y}*s)];}})()"
        )
    )


def snapshot(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r="
        + R
        + ";const e=r.entities.find(e=>e.id==="
        + json.dumps(TARGET)
        + ");return {player:r.player,cast:r.cast_preparation,last_action:r.last_action,"
        "last_action_seq:r.last_action_seq,target:e?{x:e.world_x,y:e.world_y,screen_x:e.screen_x,"
        "screen_y:e.screen_y}:null};})()"
    )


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
    assert not options.work_dir.exists(), "preserve prior Pwright state"
    assert not options.out.exists(), "preserve prior peel-walk evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    evidence: dict[str, object] = {"status": "running", "chrome": chrome, "samples": []}
    opened = False
    try:
        browser.pw("open", build_url(options.base_url, options.backend_url, options.ws_url))
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&r.map_name==="
            + json.dumps(MAP, ensure_ascii=False)
            + "&&r.player.sprite_drawn;})()"
        )
        browser.ready()
        assert request(options.backend_url.rstrip("/") + "/debug/simulation/pause") == 204
        browser.ev("window.xlqy_time('pause',0);true")
        browser.wait(R + ".timeline.paused===true")

        # Arrange: a peelable corpse 256 units to the right.
        x, y = browser.ev(R + ".player.confirmed")
        assert request(
            options.backend_url.rstrip("/")
            + "/debug/simulation/resources/showcase?"
            + urlencode(
                {
                    "map": MAP,
                    "x": round(x) + EXTRA_OFFSET,
                    "y": round(y),
                    "mode": "peel",
                    "index": 0,
                    "direction": 6,
                    "full": "false",
                }
            )
        ) == 204
        browser.wait(
            "(()=>{const e="
            + R
            + ".entities.find(e=>e.id==="
            + json.dumps(TARGET)
            + ");return e&&e.screen_x>=200&&e.has_sprite;})()"
        )
        before = snapshot(browser)
        evidence["before"] = before

        # Act: one real pointer click on the distant corpse.
        logical = (400 + before["target"]["screen_x"], 300 + before["target"]["screen_y"])
        px, py = canvas_point(browser, *logical)
        browser.activate()
        browser.pw("hover-at", str(px), str(py))
        settle(browser)
        browser.pw("click-at", str(px), str(py), "--button", "left")
        settle(browser)
        preparing = None
        for _ in range(40):
            clock_advance(browser, options.backend_url, 200)
            sample = snapshot(browser)
            evidence["samples"].append(sample)
            reason = (sample["last_action"] or {}).get("reason")
            assert reason != "resource-too-far", sample
            if (
                sample["last_action_seq"] > before["last_action_seq"]
                and reason == "preparing"
            ):
                preparing = sample
                break

        # Assert
        assert preparing is not None, "the hero never started peeling"
        assert preparing["cast"]["skill_id"] == "生活/剥取", preparing
        px_now, py_now = preparing["player"]["confirmed"]
        dx = preparing["target"]["x"] - px_now
        dy = preparing["target"]["y"] - py_now
        assert dx * dx + 4 * dy * dy < 101 * 101, preparing
        moved = abs(px_now - before["player"]["confirmed"][0])
        assert moved > 64, "the hero walked toward the corpse"

        # Finish the five-second peel. SendSpcPeelItem hands a reward to
        # SendSpcGetItem, whose RecvSpcGetItem line is 「你得到了%s，数量：%d」
        # (GameClient GameMain.cpp:2347-2352); a miss says 剥取失败
        # (GameServer GameMain.cpp:16076).
        completed = None
        for _ in range(8):
            clock_advance(browser, options.backend_url, 1000)
            sample = snapshot(browser)
            action = sample["last_action"] or {}
            if sample["last_action_seq"] > preparing["last_action_seq"] and action.get(
                "result_code"
            ) in (3, 4):
                completed = sample
                break
        assert completed is not None, "the peel never completed"
        action = completed["last_action"]
        if action["result_code"] == 3:
            text = f"你得到了{action['item_name']}，数量：1"
        else:
            text = "剥取失败"
        line = R + ".chat.find(l=>l.channel===6&&l.text===" + json.dumps(text) + ")"
        browser.wait("Boolean(" + line + ")")
        browser.pw("screenshot", "--filename", str(options.out / "completed.png"))
        evidence.update(
            status="passed",
            passed=True,
            preparing=preparing,
            completed=completed,
            system_line=browser.ev(line),
        )
    except Exception as error:
        evidence.update(status="failed", passed=False, error=str(error))
        try:
            evidence["failure_render"] = browser.ev(R)
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception:  # noqa: BLE001, S110 - retain the primary failure
            pass
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(evidence, ensure_ascii=False, indent=2) + "\n"
        )
        if opened:
            try:
                browser.pw("close")
            except Exception:  # noqa: BLE001, S110
                pass
        print(json.dumps({"status": evidence["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
