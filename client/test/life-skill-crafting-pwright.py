"""Original Combined crafting lifecycle through visible Chrome and Pwright."""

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

ACCOUNT = "crafting-account"
PASSWORD = "crafting-browser-password"
CHARACTER = "制药甲"
R = "JSON.parse(window.xlqy_render())"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build_url(base_url: str, backend_url: str, ws_url: str, asset_base: str = "") -> str:
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            # A serve-lib origin provides assets/ when given; the production
            # server serves no static art.
            "asset-base": (asset_base or static_asset_base(backend_url)).rstrip("/"),
            "account": ACCOUNT,
            "password": PASSWORD,
            "char": CHARACTER,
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
            + ");if(!n?.visible||!n.rect)throw Error('missing life-skill control');"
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
) -> None:
    browser.activate()
    x, y = semantic_point(browser, identifier)
    browser.pw("hover-at", str(x), str(y))
    settle(browser)
    if action != "hover":
        browser.pw("click-at", str(x), str(y), "--button", "left")
        settle(browser)
    actions.append(
        {
            "driver": "pwright-cdp",
            "kind": "semantic-pointer",
            "target": identifier,
            "action": action,
        }
    )


def wait_life(browser: GameBrowser, expression: str) -> None:
    browser.wait("(()=>{const life=" + R + ".window.life_skill;return life&&(" + expression + ");})()")


def tooltip_lines(browser: GameBrowser) -> list[str]:
    return browser.ev(
        R
        + ".ui_trace.nodes.filter(n=>n.id.startsWith('life-skill.tooltip.line.'))"
        ".sort((a,b)=>a.id.localeCompare(b.id,undefined,{numeric:true}))"
        ".map(n=>n.components?.text_value).filter(Boolean)"
    )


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


def modal_projection(view: dict) -> list[dict]:
    rows = []
    for node in view.get("ui_trace", {}).get("nodes", []):
        if node.get("id") == "modal" or (node.get("id") or "").startswith("modal."):
            components = node.get("components") or {}
            rows.append(
                {
                    "id": node.get("id"),
                    "visible": node.get("visible"),
                    "hit_rect": components.get("resolved_hit_rect"),
                    "paint_rect": components.get("resolved_paint_rect"),
                    "image_asset_state": components.get("image_asset_state"),
                }
            )
    return rows


def inventory_projection(view: dict) -> dict:
    inventory = view.get("inventory_state") or {}
    return {
        "bag": inventory.get("bag") or [],
        "craft": inventory.get("craft") or [],
        "cursor": inventory.get("cursor"),
    }


def checkpoint(
    browser: GameBrowser,
    output: Path,
    identifier: str,
    title: str,
    evidence: dict,
) -> dict:
    browser.activate()
    settle(browser)
    view = browser.ev(R)
    ui = browser.ev("JSON.parse(window.xlqy_ui_state())")
    path = output / f"{identifier}.png"
    browser.pw("screenshot", "--filename", str(path))
    row = {
        "id": identifier,
        "title": title,
        "screenshot": {"file": path.name, "sha256": sha256(path)},
        "life_skill": view.get("window", {}).get("life_skill"),
        "inventory": inventory_projection(view),
        "ui": ui,
        "modal": modal_projection(view),
        "semantic_ids": [
            value
            for value in view.get("semantic_ids", [])
            if value.startswith(("life-skill.", "inventory.", "modal."))
            or value in {"modal", "hud.action.inventory", "hud.action.crafting"}
        ],
        "overflow": overflow(view),
    }
    evidence["checkpoints"].append(row)
    return view


def assess(evidence: dict) -> dict[str, bool]:
    checkpoints = {row["id"]: row for row in evidence["checkpoints"]}
    actions = evidence["actions"]
    hover = evidence["hover_observations"]
    final = checkpoints.get("06-cursor-to-bag") or {}
    pending = checkpoints.get("02-pending-three") or {}
    locked = checkpoints.get("02-pending-input-locked") or {}
    cancelled = checkpoints.get("01-quantity-cancelled") or {}
    modal = checkpoints.get("01-quantity-modal") or {}
    modal_ids = {row["id"] for row in modal.get("modal") or []}
    initial_targets = [
        row["target"] for row in actions if row.get("action") == "click"
    ][:4]
    remaining = [
        (checkpoints.get(identifier) or {}).get("life_skill", {})
        .get("result", {})
        .get("remaining")
        for identifier in ("03-first-complete", "04-second-complete", "05-batch-complete")
    ]
    destroy_modal = {
        row["id"]: row for row in (checkpoints.get("07-destroy-confirm") or {}).get("modal") or []
    }
    destroyed = checkpoints.get("08-destroyed") or {}
    checks = {
        # ShowMessage(Buf, OnBeginClick): 消息提示.img 317x157 at (240,180),
        # 确定/取消 and no KmInputBox edit field.
        "destroy_uses_message_box": (destroy_modal.get("modal") or {}).get("hit_rect")
        == {"x": 24000, "y": 18000, "width": 31700, "height": 15700}
        and "modal.input" not in destroy_modal
        and {"modal.confirm", "modal.cancel", "modal.prompt"}.issubset(destroy_modal),
        "destroy_removes_the_item": all(
            slot is None for slot in ((destroyed.get("life_skill") or {}).get("slots") or [None])
        )
        and not any(
            item and item.get("name") == "止血散"
            for item in ((destroyed.get("inventory") or {}).get("bag") or [])
        ),
        "material_moved_through_original_controls": initial_targets
        == [
            "hud.action.inventory",
            "inventory.bag.0",
            "hud.action.crafting",
            "life-skill.slot.0",
        ],
        "material_hover_attributes": any(
            row.get("target") == "life-skill.slot.0"
            and any("止血草" in line for line in row.get("lines", []))
            and "数量 6" in row.get("lines", [])
            and len(row.get("lines", [])) >= 3
            for row in hover
        ),
        "source_quantity_modal": {"modal.input", "modal.confirm", "modal.cancel"}.issubset(
            modal_ids
        ),
        "cancel_starts_no_craft": (cancelled.get("life_skill") or {}).get("phase") is None,
        "batch_requested": (pending.get("life_skill") or {}).get("phase") == "pending"
        and ((pending.get("life_skill") or {}).get("result") or {}).get("remaining") == 3,
        "pending_input_is_locked": "LifeSkill" in ((locked.get("ui") or {}).get("open") or [])
        and (locked.get("life_skill") or {}).get("selected_operation") == 7
        and ((locked.get("life_skill") or {}).get("result") or {}).get("remaining") == 3,
        "three_authoritative_timer_phases": remaining == [2, 1, 0],
        "materials_consumed": all(
            slot is None for slot in ((final.get("life_skill") or {}).get("slots") or [])
        ),
        "completed_cursor_output_moved_to_bag": (final.get("life_skill") or {}).get("phase")
        == "completed"
        and ((final.get("life_skill") or {}).get("result") or {}).get("remaining") == 0
        and any(
            item.get("name") == "止血散"
            for item in ((final.get("inventory") or {}).get("bag") or [])
        )
        and (final.get("inventory") or {}).get("cursor") is None,
        "real_pointer_and_keyboard_only": actions
        and all(row.get("driver") == "pwright-cdp" for row in actions)
        and sum(row.get("kind") == "keyboard" and row.get("typed") == "3" for row in actions)
        == 2
        and any(row.get("target") == "inventory.bag.10" for row in actions),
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
    assert not options.out.exists(), "preserve prior crafting evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    evidence: dict[str, object] = {
        "status": "running",
        "scenario": "original-combined-crafting-pwright-flatbuffers",
        "chrome": chrome,
        "url": build_url(options.base_url, options.backend_url, options.ws_url, options.asset_base),
        "actions": [],
        "checkpoints": [],
        "hover_observations": [],
        "sprite_gates": [],
    }
    opened = False

    try:
        browser.pw("open", evidence["url"])
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&s.account==="
            + json.dumps(ACCOUNT)
            + "&&r.hud?.name==="
            + json.dumps(CHARACTER, ensure_ascii=False)
            + "&&r.player.sprite_drawn;})()"
        )
        browser.ready()
        evidence["websocket_preflight"] = browser.websocket_preflight()
        browser.ev("window.xlqy_debug?.(true);true")
        evidence["sprite_gates"].append(sprite_gate(browser.ev(R)))
        assert post(options.backend_url.rstrip("/") + "/debug/simulation/pause") == 204

        # Arrange: carry the real six-herb stack into the original Combined slot.
        pointer(browser, "hud.action.inventory", evidence["actions"])
        browser.wait(R + ".semantic_ids.includes('inventory.bag.0')")
        pointer(browser, "inventory.bag.0", evidence["actions"])
        browser.wait("JSON.parse(window.xlqy_ui_state()).carried?.source==='Bag:0'")
        pointer(browser, "hud.action.crafting", evidence["actions"])
        browser.wait(
            "(()=>{const u=JSON.parse(window.xlqy_ui_state());return "
            "u.open.includes('LifeSkill')&&u.open.includes('Inventory')"
            "&&u.carried?.source==='Bag:0';})()"
        )
        pointer(browser, "life-skill.slot.0", evidence["actions"])
        wait_life(browser, "life.slots[0]?.name==='止血草'&&life.slots[0]?.quantity===6")
        pointer(browser, "life-skill.slot.0", evidence["actions"], "hover")
        browser.wait(R + ".semantic_ids.includes('life-skill.tooltip')")
        lines = tooltip_lines(browser)
        evidence["hover_observations"].append(
            {"target": "life-skill.slot.0", "lines": lines}
        )
        checkpoint(browser, options.out, "00-material-hover", "材料属性悬停", evidence)

        pointer(browser, "life-skill.operation.7", evidence["actions"])
        wait_life(browser, "life.selected_operation===7")
        recipe_index = browser.ev(
            R + ".window.life_skill.recipes.findIndex(row=>row.recipe==='止血散')"
        )
        assert recipe_index >= 0, "typed 止血散 recipe is absent"
        pointer(browser, f"life-skill.recipe.{recipe_index}", evidence["actions"])
        wait_life(browser, f"life.selected_recipe==={recipe_index}")

        def open_quantity_modal() -> None:
            pointer(browser, "life-skill.execute", evidence["actions"])
            browser.wait(
                "JSON.parse(window.xlqy_ui_state()).modal?.startsWith('CraftQuantityInput:')"
            )
            settle(browser)
            browser.wait(
                "['modal.input','modal.confirm','modal.cancel'].every(id=>{const n="
                + R
                + ".ui_trace.nodes.find(n=>n.id===id);return n?.visible"
                "&&n.components?.resolved_hit_rect;})"
            )

        def enter_quantity() -> None:
            pointer(browser, "modal.input", evidence["actions"])
            browser.pw("press", "Meta+a")
            browser.pw("type", "3")
            evidence["actions"].append(
                {
                    "driver": "pwright-cdp",
                    "kind": "keyboard",
                    "target": "modal.input",
                    "typed": "3",
                }
            )
            settle(browser)

        # Act/Assert: cancellation must not leak a request to the server.
        open_quantity_modal()
        checkpoint(browser, options.out, "01-quantity-modal", "原版数量输入框", evidence)
        enter_quantity()
        pointer(browser, "modal.cancel", evidence["actions"])
        browser.wait("JSON.parse(window.xlqy_ui_state()).modal==null")
        checkpoint(browser, options.out, "01-quantity-cancelled", "取消不开始制作", evidence)
        assert browser.ev(R + ".window.life_skill.phase") is None

        # Act: submit three and prove the Combined screen consumes forbidden input.
        open_quantity_modal()
        enter_quantity()
        pointer(browser, "modal.confirm", evidence["actions"])
        wait_life(browser, "life.phase==='pending'&&life.result?.remaining===3")
        checkpoint(browser, options.out, "02-pending-three", "提交三件开始读条", evidence)
        pointer(browser, "window.LifeSkill.close", evidence["actions"])
        pointer(browser, "life-skill.operation.0", evidence["actions"])
        checkpoint(
            browser,
            options.out,
            "02-pending-input-locked",
            "制作中关闭与切页被锁定",
            evidence,
        )

        # Act: only authoritative server time may complete each item.
        for remaining, identifier, title in (
            (2, "03-first-complete", "第一件完成，剩余二件"),
            (1, "04-second-complete", "第二件完成，剩余一件"),
            (0, "05-batch-complete", "第三件完成，产物在光标"),
        ):
            assert (
                post(options.backend_url.rstrip("/") + "/debug/simulation/advance/3000")
                == 204
            )
            wait_life(
                browser,
                f"life.result?.remaining==={remaining}&&life.result?.output==='止血散'",
            )
            checkpoint(browser, options.out, identifier, title, evidence)

        # The product that reached the empty cursor came through
        # SendSpcGetItem: RecvSpcGetItem logs 「你得到了%s，数量：%d」
        # (GameClient GameMain.cpp:2347-2352).
        receipt_line = (
            R + ".chat.find(l=>l.channel===6&&l.text==='你得到了止血散，数量：1')"
        )
        browser.wait("Boolean(" + receipt_line + ")")
        evidence["item_receipt_line"] = browser.ev(receipt_line)

        browser.wait("JSON.parse(window.xlqy_ui_state()).carried?.source==='Cursor'")
        browser.wait(R + ".semantic_ids.includes('inventory.bag.10')")
        pointer(browser, "inventory.bag.10", evidence["actions"])
        browser.wait(
            "(()=>{const r="
            + R
            + ",u=JSON.parse(window.xlqy_ui_state());return "
            "r.inventory_state.bag.some(i=>i.name==='止血散')&&u.carried==null;})()"
        )
        checkpoint(browser, options.out, "06-cursor-to-bag", "产物放入背包", evidence)

        # Act: 销毁 (Combined.cpp case 20) through the original KmMessageBox.
        # The batch output was just placed in bag slot 10.
        pointer(browser, "inventory.bag.10", evidence["actions"])
        browser.wait("JSON.parse(window.xlqy_ui_state()).carried!=null")
        pointer(browser, "life-skill.slot.0", evidence["actions"])
        wait_life(browser, "life.slots[0]?.name==='止血散'")
        for _ in range(10):
            pointer(browser, "life-skill.operation-list.scroll.down", evidence["actions"])
        browser.wait(R + ".semantic_ids.includes('life-skill.operation.20')")
        pointer(browser, "life-skill.operation.20", evidence["actions"])
        wait_life(browser, "life.selected_operation===20")
        pointer(browser, "life-skill.execute", evidence["actions"])
        browser.wait(
            "JSON.parse(window.xlqy_ui_state()).modal?.startsWith('Confirm:生活技能销毁「止血散」×')"
        )
        settle(browser)
        checkpoint(browser, options.out, "07-destroy-confirm", "销毁确认（消息框）", evidence)
        pointer(browser, "modal.confirm", evidence["actions"])
        wait_life(browser, "life.phase==='pending'&&life.result?.action===20")
        assert post(options.backend_url.rstrip("/") + "/debug/simulation/advance/3000") == 204
        wait_life(
            browser,
            "life.result?.action===20&&life.result?.reason==='destroyed'"
            "&&life.slots.every(s=>s==null)",
        )
        checkpoint(browser, options.out, "08-destroyed", "销毁成功", evidence)

        checks = assess(evidence)
        evidence.update(status="passed", passed=True, checks=checks)
    except Exception as error:
        evidence.update(status="failed", passed=False, error=str(error))
        try:
            evidence["failure"] = {
                "render": browser.ev(R),
                "ui": browser.ev("JSON.parse(window.xlqy_ui_state())"),
            }
            failure = options.out / "failure.png"
            browser.pw("screenshot", "--filename", str(failure))
            evidence["failure_screenshot"] = {
                "file": failure.name,
                "sha256": sha256(failure),
            }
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
            except Exception:  # noqa: BLE001, S110 - retain the primary result
                pass
        print(
            json.dumps(
                {
                    "status": evidence["status"],
                    "checkpoints": len(evidence["checkpoints"]),
                    "actions": len(evidence["actions"]),
                },
                ensure_ascii=False,
            )
        )


if __name__ == "__main__":
    main()
