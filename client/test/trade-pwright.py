"""Two-player direct trade through dedicated Chrome CDP and Pwright only."""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def inventory_has(value: dict, name: str, quantity: int) -> bool:
    return any(
        item.get("name") == name and item.get("quantity") == quantity
        for item in ((value.get("inventory_state") or {}).get("bag") or [])
    )


def inventory_item_count(value: dict) -> int:
    return len((value.get("inventory_state") or {}).get("bag") or [])


def assess(checkpoints: dict, actions: list[dict], hovers: list[dict]) -> dict:
    cancelled = checkpoints.get("cancelled") or {}
    completed = checkpoints.get("completed") or {}
    checks = {
        "invitation_rejected_without_opening_trade": (
            checkpoints.get("rejected", {}).get("beta_prompt") is None
            and checkpoints.get("rejected", {}).get("alpha_trade") is None
        ),
        "sparse_items_and_gold_project_to_both_players": (
            checkpoints.get("offered", {}).get("alpha_mine", {}).get("gold") == 400
            and checkpoints.get("offered", {}).get("alpha_theirs", {}).get("gold")
            == 125
            and checkpoints.get("offered", {}).get("beta_mine", {}).get("gold") == 125
            and checkpoints.get("offered", {}).get("beta_theirs", {}).get("gold")
            == 400
            and checkpoints.get("offered", {}).get("alpha_mine", {}).get("items", [])[5]
            == "止血散"
            and checkpoints.get("offered", {}).get("beta_mine", {}).get("items", [])[9]
            == "馒头"
        ),
        "offer_change_invalidates_prior_lock": (
            checkpoints.get("lock_invalidated", {}).get("alpha_mine_locked") is False
            and checkpoints.get("lock_invalidated", {}).get("beta_theirs_locked") is False
            and checkpoints.get("lock_invalidated", {}).get("beta_gold") == 126
        ),
        "cancel_rolls_back_inventory_and_gold": (
            cancelled.get("alpha_gold") == 10000
            and cancelled.get("beta_gold") == 10000
            and inventory_has(cancelled.get("alpha") or {}, "止血散", 2)
            and not inventory_has(cancelled.get("alpha") or {}, "馒头", 3)
            and inventory_has(cancelled.get("beta") or {}, "馒头", 3)
            and not inventory_has(cancelled.get("beta") or {}, "止血散", 2)
        ),
        "double_confirm_completes_atomic_exchange": (
            completed.get("alpha_gold") == 9725
            and completed.get("beta_gold") == 10275
            and inventory_has(completed.get("alpha") or {}, "馒头", 3)
            and not inventory_has(completed.get("alpha") or {}, "止血散", 2)
            and inventory_has(completed.get("beta") or {}, "止血散", 2)
            and not inventory_has(completed.get("beta") or {}, "馒头", 3)
        ),
        "both_trade_sides_expose_item_tooltips": (
            len(hovers) == 4
            and all(row.get("lines") for row in hovers)
            and {row.get("side") for row in hovers} == {"self", "partner"}
            and {row.get("role") for row in hovers} == {"alpha", "beta"}
        ),
        "real_pointer_and_keyboard_only": (
            len(actions) >= 30
            and all(row.get("driver") == "pwright-cdp" for row in actions)
            and sum("typed" in row for row in actions) >= 5
            and not any("xlqy_ui" in json.dumps(row) for row in actions)
        ),
        "render_gates_healthy": all(
            row.get("actor_failures") == 0 and row.get("player_sprite") is True
            for row in checkpoints.get("render_gates") or []
        ),
    }
    return {"passed": all(checks.values()), "checks": checks}


def assess_negative(checkpoints: dict, actions: list[dict]) -> dict:
    insufficient = checkpoints.get("insufficient_gold") or {}
    capacity = checkpoints.get("capacity_rejected") or {}
    disconnected = checkpoints.get("disconnected") or {}
    checks = {
        "over_carried_gold_is_clamped_to_carried_gold": (
            insufficient.get("alpha_reason") == ""
            and insufficient.get("alpha_gold") == 10
            and insufficient.get("beta_partner_gold") == 10
        ),
        # Source RecvTradeOk (GameMain.cpp:4168-4199) has no receiver
        # capacity check: a full bag completes the trade and the item waits in
        # the receiver's trade list (production_e2e full-receiver case).
        "full_receiver_completes_into_trade_list": (
            capacity.get("alpha_reason") == "completed"
            and capacity.get("beta_reason") == "completed"
            and capacity.get("alpha_gold") == 0
            and capacity.get("beta_gold") == 110
            and not inventory_has(capacity.get("alpha") or {}, "金鳞刀", 1)
            and not inventory_has(capacity.get("beta") or {}, "金鳞刀", 1)
            and inventory_item_count(capacity.get("beta") or {}) == 1000
        ),
        "partner_disconnect_cleans_up_survivor": (
            disconnected.get("beta_reason") == "partner-disconnected"
            and disconnected.get("beta_partner") == ""
            and disconnected.get("beta_gold") == 110
            and inventory_item_count(disconnected.get("beta") or {}) == 1000
            and not inventory_has(disconnected.get("beta") or {}, "金鳞刀", 1)
        ),
        "real_pointer_keyboard_and_tab_close_only": (
            len(actions) >= 25
            and all(row.get("driver") == "pwright-cdp" for row in actions)
            and any("typed" in row for row in actions)
            and any(row.get("kind") == "tab-close" for row in actions)
            and not any("xlqy_ui" in json.dumps(row) for row in actions)
        ),
        "render_gates_healthy": all(
            row.get("actor_failures") == 0 and row.get("player_sprite") is True
            for row in checkpoints.get("render_gates") or []
        ),
    }
    return {"passed": all(checks.values()), "checks": checks}


def render(browser: GameBrowser) -> dict:
    return browser.ev("JSON.parse(window.xlqy_render())")


def ready(browser: GameBrowser, character: str) -> dict:
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),"
        "r=JSON.parse(window.xlqy_render());return window.xlqy_ready===true&&"
        f"s.screen==='Game'&&r.hud?.name==={json.dumps(character)};}})()"
    )
    browser.ready()
    value = render(browser)
    return {
        "role": character,
        "player_sprite": (value.get("player") or {}).get("sprite_drawn"),
        "actor_failures": (value.get("actor_sprites") or {}).get("failed"),
        "actor_loaded": (value.get("actor_sprites") or {}).get("loaded"),
        "actor_count": value.get("actor_count"),
    }


def click(browser: GameBrowser, identifier: str, actions: list[dict]) -> None:
    browser.activate()
    browser.click(identifier)
    # The egui pointer event is reduced and flushed to the websocket on the
    # following Bevy frames.  Do not background this player's tab before that
    # boundary has run, otherwise a two-tab journey can lose the last click.
    browser.ev(
        "new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))"
    )
    actions.append(
        {"driver": "pwright-cdp", "kind": "semantic-pointer", "target": identifier}
    )


def press_text(
    browser: GameBrowser, identifier: str, text: str, actions: list[dict]
) -> None:
    browser.wait(
        "JSON.parse(window.xlqy_render()).semantic_ids.includes("
        + json.dumps(identifier)
        + ")"
    )
    click(browser, identifier, actions)
    for _ in range(24):
        browser.pw("press", "Backspace")
    for character in text:
        browser.pw("press", character)
    actions.append(
        {
            "driver": "pwright-cdp",
            "kind": "keyboard",
            "target": identifier,
            "typed": text,
        }
    )


def input_trade_gold(browser: GameBrowser, value: int, actions: list[dict]) -> None:
    click(browser, "trade.self.gold-input", actions)
    press_text(browser, "modal.input", str(value), actions)
    click(browser, "modal.confirm", actions)


def select_nearby(
    browser: GameBrowser, target: str, actions: list[dict], *, open_inventory: bool
) -> int:
    if "Nearby" not in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
        click(browser, "hud.action.interact", actions)
    browser.wait(
        "(()=>{const p=JSON.parse(window.xlqy_render()).window?.nearby?.players??[];"
        "return p.some(v=>v.name==="
        + json.dumps(target)
        + ");})()"
    )
    players = browser.ev(
        "JSON.parse(window.xlqy_render()).window.nearby.players"
    )
    index = next(i for i, player in enumerate(players) if player["name"] == target)
    click(browser, f"nearby.player.{index}", actions)
    if open_inventory:
        click(browser, "window.Nearby.close", actions)
        click(browser, "hud.action.inventory", actions)
    return index


def start_trade(
    alpha: GameBrowser,
    beta: GameBrowser,
    actions: list[dict],
    *,
    alpha_name: str,
    beta_name: str,
    accept: bool,
) -> None:
    select_nearby(alpha, beta_name, actions, open_inventory=False)
    click(alpha, "nearby.action.1", actions)
    # The original Nearby panel occupies the same window group as Inventory.
    # Restore the bag through the real HUD after sending the invitation so the
    # accepted Trade panel and Inventory are both available for item transfer.
    click(alpha, "window.Nearby.close", actions)
    if "Inventory" not in alpha.ev("JSON.parse(window.xlqy_ui_state()).open"):
        click(alpha, "hud.action.inventory", actions)
    alpha.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
    beta.activate()
    beta.wait(
        "(()=>{const p=JSON.parse(window.xlqy_render()).window?.message_tip;"
        "return p?.kind==='trade-invitation'&&p.actor==="
        + json.dumps(alpha_name)
        + ";})()"
    )
    click(beta, "message-tip.accept" if accept else "message-tip.reject", actions)


def wait_trade(browser: GameBrowser, expression: str) -> dict:
    browser.activate()
    browser.wait(
        "(()=>{const t=JSON.parse(window.xlqy_render()).window?.trade;"
        "return !!t&&(" + expression + ");})()"
    )
    return (render(browser).get("window") or {}).get("trade") or {}


def trade_projection(browser: GameBrowser) -> dict | None:
    return (render(browser).get("window") or {}).get("trade")


def offer_items_and_gold(
    alpha: GameBrowser, beta: GameBrowser, actions: list[dict]
) -> None:
    click(alpha, "inventory.bag.0", actions)
    click(alpha, "trade.self.slot.5", actions)
    wait_trade(alpha, "t.mine.items[5]==='止血散'")
    wait_trade(beta, "t.theirs.items[5]==='止血散'")
    # Pick 馒头 by name: its bag slot follows the fixture's starter items.
    mantou = next(
        item["index"]
        for item in render(beta)["inventory_state"]["bag"]
        if item["name"] == "馒头"
    )
    click(beta, f"inventory.bag.{mantou}", actions)
    click(beta, "trade.self.slot.9", actions)
    wait_trade(beta, "t.mine.items[9]==='馒头'")
    wait_trade(alpha, "t.theirs.items[9]==='馒头'")
    input_trade_gold(alpha, 400, actions)
    wait_trade(alpha, "t.mine.gold===400")
    wait_trade(beta, "t.theirs.gold===400")
    input_trade_gold(beta, 125, actions)
    wait_trade(beta, "t.mine.gold===125")
    wait_trade(alpha, "t.theirs.gold===125")


def hover_trade_item(
    browser: GameBrowser,
    role: str,
    side: str,
    slot: int,
    hovers: list[dict],
) -> None:
    browser.activate()
    identifier = f"trade.{side}.slot.{slot}"
    x, y = browser.ev(
        "(()=>{const r=JSON.parse(window.xlqy_render()),n=r.ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier)
        + ");if(!n?.rect)throw Error('missing hover target');"
        "const q=n.rect,c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);return [Math.round(c.left+(c.width-800*s)/2+"
        "(q.x+q.width/2)/100*s),Math.round(c.top+(c.height-600*s)/2+"
        "(q.y+q.height/2)/100*s)];})()"
    )
    browser.pw("hover-at", str(x), str(y))
    browser.ev(
        "new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))"
    )
    browser.wait(
        "JSON.parse(window.xlqy_render()).semantic_ids.includes('trade.tooltip')"
    )
    lines = browser.ev(
        "JSON.parse(window.xlqy_render()).ui_trace.nodes.filter(n=>"
        "n.id.startsWith('trade.tooltip.line.')).sort((a,b)=>"
        "a.id.localeCompare(b.id,undefined,{numeric:true})).map(n=>n.components?.text_value)"
        ".filter(Boolean)"
    )
    hovers.append({"role": role, "side": side, "slot": slot, "lines": lines})


def snapshot_inventory(browser: GameBrowser) -> dict:
    value = render(browser)
    return {
        "inventory_state": value.get("inventory_state"),
        "gold": (value.get("hud") or {}).get("gold"),
    }


def screenshot(browser: GameBrowser, folder: Path, name: str) -> None:
    browser.activate()
    browser.pw("screenshot", "--filename", str((folder / f"{name}.png").resolve()))


def close(browser: GameBrowser) -> None:
    try:
        browser.activate()
        browser.pw("close")
    except Exception:  # noqa: BLE001, S110 - retain the primary result
        pass


def run_positive(
    alpha: GameBrowser,
    beta: GameBrowser,
    alpha_name: str,
    beta_name: str,
    actions: list[dict],
    hovers: list[dict],
    checkpoints: dict,
    output: Path,
) -> dict:
    start_trade(
        alpha,
        beta,
        actions,
        alpha_name=alpha_name,
        beta_name=beta_name,
        accept=False,
    )
    beta.activate()
    beta.wait("JSON.parse(window.xlqy_render()).window?.message_tip==null")
    checkpoints["rejected"] = {
        "beta_prompt": (render(beta).get("window") or {}).get("message_tip"),
        "alpha_trade": trade_projection(alpha),
    }

    start_trade(
        alpha,
        beta,
        actions,
        alpha_name=alpha_name,
        beta_name=beta_name,
        accept=True,
    )
    wait_trade(alpha, "t.partner===" + json.dumps(beta_name))
    wait_trade(beta, "t.partner===" + json.dumps(alpha_name))
    offer_items_and_gold(alpha, beta, actions)
    alpha_trade = trade_projection(alpha) or {}
    beta_trade = trade_projection(beta) or {}
    checkpoints["offered"] = {
        "alpha_mine": alpha_trade.get("mine"),
        "alpha_theirs": alpha_trade.get("theirs"),
        "beta_mine": beta_trade.get("mine"),
        "beta_theirs": beta_trade.get("theirs"),
    }
    hover_trade_item(alpha, "alpha", "self", 5, hovers)
    hover_trade_item(alpha, "alpha", "partner", 9, hovers)
    hover_trade_item(beta, "beta", "self", 9, hovers)
    hover_trade_item(beta, "beta", "partner", 5, hovers)
    screenshot(alpha, output, "00-offered")

    click(alpha, "trade.action.lock", actions)
    wait_trade(alpha, "t.mine.locked===true")
    wait_trade(beta, "t.theirs.locked===true")
    input_trade_gold(beta, 126, actions)
    alpha_changed = wait_trade(alpha, "t.mine.locked===false&&t.theirs.gold===126")
    beta_changed = wait_trade(beta, "t.theirs.locked===false&&t.mine.gold===126")
    checkpoints["lock_invalidated"] = {
        "alpha_mine_locked": alpha_changed["mine"]["locked"],
        "beta_theirs_locked": beta_changed["theirs"]["locked"],
        "beta_gold": beta_changed["mine"]["gold"],
    }
    click(alpha, "trade.action.cancel", actions)
    alpha.wait("JSON.parse(window.xlqy_render()).window?.trade?.partner==='' ")
    beta.activate()
    beta.wait("JSON.parse(window.xlqy_render()).window?.trade?.partner==='' ")
    # The rolled-back bags arrive after the trade window closes; read them
    # once both authoritative inventories are back.
    for browser, item in ((alpha, "止血散"), (beta, "馒头")):
        browser.activate()
        browser.wait(
            "JSON.parse(window.xlqy_render()).inventory_state.bag.some(i=>i.name==="
            + json.dumps(item, ensure_ascii=False)
            + ")"
        )
    alpha_cancelled = snapshot_inventory(alpha)
    beta_cancelled = snapshot_inventory(beta)
    checkpoints["cancelled"] = {
        "alpha": alpha_cancelled,
        "beta": beta_cancelled,
        "alpha_gold": alpha_cancelled["gold"],
        "beta_gold": beta_cancelled["gold"],
    }
    screenshot(beta, output, "01-cancelled")

    start_trade(
        alpha,
        beta,
        actions,
        alpha_name=alpha_name,
        beta_name=beta_name,
        accept=True,
    )
    wait_trade(alpha, "t.partner===" + json.dumps(beta_name))
    wait_trade(beta, "t.partner===" + json.dumps(alpha_name))
    offer_items_and_gold(alpha, beta, actions)
    click(alpha, "trade.action.lock", actions)
    wait_trade(beta, "t.theirs.locked===true")
    click(beta, "trade.action.lock", actions)
    wait_trade(alpha, "t.mine.locked===true&&t.theirs.locked===true")
    click(alpha, "trade.action.confirm", actions)
    wait_trade(beta, "t.theirs.confirmed===true")
    click(beta, "trade.action.confirm", actions)
    alpha.activate()
    alpha.wait(
        "(()=>{const r=JSON.parse(window.xlqy_render());return r.hud?.gold===9725&&"
        "(r.inventory_state?.bag??[]).some(v=>v.name==='馒头'&&v.quantity===3);})()"
    )
    beta.activate()
    beta.wait(
        "(()=>{const r=JSON.parse(window.xlqy_render());return r.hud?.gold===10275&&"
        "(r.inventory_state?.bag??[]).some(v=>v.name==='止血散'&&v.quantity===2);})()"
    )
    alpha_completed = snapshot_inventory(alpha)
    beta_completed = snapshot_inventory(beta)
    checkpoints["completed"] = {
        "alpha": alpha_completed,
        "beta": beta_completed,
        "alpha_gold": alpha_completed["gold"],
        "beta_gold": beta_completed["gold"],
    }
    screenshot(alpha, output, "02-completed")
    return assess(checkpoints, actions, hovers)


def run_negative(
    alpha: GameBrowser,
    beta: GameBrowser,
    alpha_name: str,
    beta_name: str,
    actions: list[dict],
    checkpoints: dict,
    output: Path,
) -> dict:
    start_trade(
        alpha,
        beta,
        actions,
        alpha_name=alpha_name,
        beta_name=beta_name,
        accept=True,
    )
    wait_trade(alpha, "t.partner===" + json.dumps(beta_name))
    wait_trade(beta, "t.partner===" + json.dumps(alpha_name))
    # SHOP-15 (3f3f3b939, c080da004): the client clamps an over-carried
    # amount to all carried gold (10), which both sides see; only a raw
    # over-carried request is refused, and then to the sender alone.
    input_trade_gold(alpha, 11, actions)
    alpha_insufficient = wait_trade(alpha, "t.reason===''&&t.mine.gold===10")
    beta_insufficient = wait_trade(beta, "t.theirs.gold===10")
    checkpoints["insufficient_gold"] = {
        "alpha_reason": alpha_insufficient["reason"],
        "beta_reason": beta_insufficient["reason"],
        "alpha_gold": alpha_insufficient["mine"]["gold"],
        "beta_partner_gold": beta_insufficient["theirs"]["gold"],
    }
    screenshot(alpha, output, "00-insufficient-gold")

    click(alpha, "inventory.bag.0", actions)
    click(alpha, "trade.self.slot.0", actions)
    wait_trade(alpha, "t.mine.items[0]==='金鳞刀'")
    wait_trade(beta, "t.theirs.items[0]==='金鳞刀'")
    click(alpha, "trade.action.lock", actions)
    wait_trade(beta, "t.theirs.locked===true")
    click(beta, "trade.action.lock", actions)
    wait_trade(alpha, "t.mine.locked===true&&t.theirs.locked===true")
    click(alpha, "trade.action.confirm", actions)
    wait_trade(beta, "t.theirs.confirmed===true")
    click(beta, "trade.action.confirm", actions)
    alpha_rejected = wait_trade(alpha, "t.partner===''&&t.reason==='completed'")
    beta_rejected = wait_trade(beta, "t.partner===''&&t.reason==='completed'")
    for browser, gold in ((alpha, 0), (beta, 110)):
        browser.activate()
        browser.wait(f"JSON.parse(window.xlqy_render()).hud?.gold==={gold}")
    alpha_capacity = snapshot_inventory(alpha)
    beta_capacity = snapshot_inventory(beta)
    checkpoints["capacity_rejected"] = {
        "alpha_reason": alpha_rejected["reason"],
        "beta_reason": beta_rejected["reason"],
        "alpha": alpha_capacity,
        "beta": beta_capacity,
        "alpha_gold": alpha_capacity["gold"],
        "beta_gold": beta_capacity["gold"],
    }
    screenshot(beta, output, "01-capacity-rollback")

    start_trade(
        alpha,
        beta,
        actions,
        alpha_name=alpha_name,
        beta_name=beta_name,
        accept=True,
    )
    wait_trade(alpha, "t.partner===" + json.dumps(beta_name))
    wait_trade(beta, "t.partner===" + json.dumps(alpha_name))
    screenshot(beta, output, "02-before-disconnect")
    alpha.activate()
    alpha.pw("close")
    actions.append(
        {"driver": "pwright-cdp", "kind": "tab-close", "target": "alpha"}
    )
    beta_disconnected = wait_trade(
        beta, "t.partner===''&&t.reason==='partner-disconnected'"
    )
    beta_survivor = snapshot_inventory(beta)
    checkpoints["disconnected"] = {
        "beta_reason": beta_disconnected["reason"],
        "beta_partner": beta_disconnected["partner"],
        "beta": beta_survivor,
        "beta_gold": beta_survivor["gold"],
    }
    screenshot(beta, output, "03-disconnect-cleanup")
    return assess_negative(checkpoints, actions)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--alpha-url", required=True)
    parser.add_argument("--beta-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--mode", choices=("positive", "negative"), default="positive")
    parser.add_argument("--alpha-character", default="交易甲")
    parser.add_argument("--beta-character", default="交易乙")
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not options.out.exists(), "preserve prior trade evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    alpha = GameBrowser(options.work_dir / "alpha")
    beta = GameBrowser(options.work_dir / "beta")
    alpha.work_dir.mkdir()
    beta.work_dir.mkdir()
    checkpoints: dict = {"render_gates": []}
    actions: list[dict] = []
    hovers: list[dict] = []
    report: dict[str, object] = {
        "status": "running",
        "scenario": f"direct-trade-two-player-pwright-{options.mode}",
        "chrome": chrome,
    }
    try:
        alpha.pw("open", options.alpha_url)
        checkpoints["render_gates"].append(ready(alpha, options.alpha_character))
        beta.pw("open", options.beta_url)
        checkpoints["render_gates"].append(ready(beta, options.beta_character))
        select_nearby(alpha, options.beta_character, actions, open_inventory=True)
        select_nearby(beta, options.alpha_character, actions, open_inventory=True)

        if options.mode == "negative":
            result = run_negative(
                alpha,
                beta,
                options.alpha_character,
                options.beta_character,
                actions,
                checkpoints,
                options.out,
            )
        else:
            result = run_positive(
                alpha,
                beta,
                options.alpha_character,
                options.beta_character,
                actions,
                hovers,
                checkpoints,
                options.out,
            )
        report.update(
            status="passed" if result["passed"] else "failed",
            passed=result["passed"],
            checks=result["checks"],
            checkpoints=checkpoints,
            actions=actions,
            hovers=hovers,
        )
        assert result["passed"], result["checks"]
    except Exception as error:
        report.update(
            status="failed",
            passed=False,
            error=repr(error),
            checkpoints=checkpoints,
            actions=actions,
            hovers=hovers,
        )
        for role, browser in (("alpha", alpha), ("beta", beta)):
            try:
                report[f"failure_{role}"] = render(browser)
                screenshot(browser, options.out, f"failure-{role}")
            except Exception as capture_error:  # noqa: BLE001
                report[f"failure_{role}_capture_error"] = repr(capture_error)
        raise
    finally:
        options.out.joinpath("report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        close(alpha)
        close(beta)
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
