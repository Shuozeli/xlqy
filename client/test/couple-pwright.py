"""Couples in the full Web client: two real sessions from the first question to
the last reward, and once more after a divorce.

The host test (production_e2e/couple_browser.rs) calls this once per phase and
moves the favour of the two in between, for it takes weeks to grow:

lovers    they team up, become a couple, and play 感受平淡
married   ring, dress, lock and knot, invitation, wedding, the other four
          lines (he leaves the team once, she reloads her page once), divorce
again     a couple once more: 感受平淡 tells its end again and pays nothing
wed-again lock and knot anew, and the second wedding with the old rings

Every talk, answer, blow, pickup and item use goes through the client; answers,
team and bag through real pointer clicks. The debug-only routes only bring the
people and the monsters next to the two.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import subprocess
import time
import traceback
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME

DAILY_SPEC = importlib.util.spec_from_file_location(
    "daily_loop_pwright", Path(__file__).with_name("daily-loop-first-pwright.py")
)
assert DAILY_SPEC is not None and DAILY_SPEC.loader is not None
DAILY = importlib.util.module_from_spec(DAILY_SPEC)
DAILY_SPEC.loader.exec_module(DAILY)

R = "JSON.parse(window.xlqy_render())"
PASSWORD = "couple-password"
MAP = "杭州城"
HE = ("couple-he", "情缘男")
SHE = ("couple-she", "情缘女")
MONSTERS_AT_ONCE = 6
ONLY_ONCE = "只能领一次"


def quoted(text: str) -> str:
    return json.dumps(text, ensure_ascii=False)


class Player:
    """One of the two, in a page of its own."""

    def __init__(self, options: argparse.Namespace, who: tuple[str, str], report: dict):
        self.account, self.name = who
        self.options = options
        work = options.work_dir / self.account
        work.mkdir(parents=True)
        # A page behind another one draws no frames, so each has a Chrome of
        # its own where the host gives two.
        second = os.environ.get("XLQY_CDP_URL_SECOND")
        self.browser = GameBrowser(work, second) if second and who == SHE else GameBrowser(work)
        self.actions: list[dict] = []
        self.report = report
        self.shots = 0

    def url(self) -> str:
        return self.options.base_url.rstrip("/") + "/?" + urlencode(
            {
                "asset-base": self.options.asset_base.rstrip("/"),
                "account": self.account,
                "password": PASSWORD,
                "char": self.name,
                "debug-simulation": "1",
                "ws-url": self.options.ws_url,
                "server-http-base": self.options.backend_url.rstrip("/"),
            }
        )

    def enter(self) -> None:
        self.browser.pw("open", self.url())
        self.in_game()

    def in_game(self) -> None:
        self.browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state());return s.screen==='Game'&&"
            + R + ".hud?.name===" + quoted(self.name) + ";})()",
            120_000,
        )
        self.browser.activate()
        self.browser.ready()

    def reload(self) -> None:
        self.browser.activate()
        self.browser.reload_page()
        self.in_game()

    def state(self) -> dict:
        return self.browser.ev(
            "(()=>{const r=" + R + ",count={};for(const c of r.inventory_state.bag){const i=c.item??c;"
            "if(i?.name)count[i.name]=(count[i.name]??0)+(i.quantity??1);}"
            "return {bag:count,gold:Number(r.character_state.gold),tasks:r.task_variables,"
            "dialogue:r.dialogue,members:r.team_state.members.map(m=>m.name),"
            "tip:r.window.message_tip,seen:document.visibilityState,"
            "chat:r.chat.map(l=>l.text),last_action:r.last_action,at:r.player.confirmed};})()"
        )

    def count(self, item: str) -> int:
        return self.state()["bag"].get(item, 0)

    def until(self, predicate, what: str, seconds: float = 40) -> dict:
        self.browser.activate()
        deadline, shown = time.monotonic() + seconds, time.monotonic()
        while True:
            state = self.state()
            if predicate(state):
                return state
            if time.monotonic() > shown + 5:
                self.browser.activate()
                shown = time.monotonic()
            if time.monotonic() > deadline:
                state["chat"] = state["chat"][-12:]
                raise AssertionError(f"{self.name}: {what} did not come: {state}")
            time.sleep(0.3)

    def told(self, text: str) -> None:
        self.until(lambda state: any(text in line for line in state["chat"]), text)

    def shot(self, name: str) -> None:
        self.shots += 1
        file = f"{self.options.phase}-{self.account[7:]}-{self.shots:02d}-{name}.png"
        self.browser.activate()
        self.browser.pw("screenshot", "--filename", str(self.options.out / file))

    def click_if_there(self, control: str) -> bool:
        if not DAILY.visible_control(self.browser, control):
            return False
        self.browser.click(control)
        return True

    def window(self, name: str, hud: str) -> None:
        for _ in range(3):
            if self.browser.ev(R + ".window.open.includes(" + quoted(name) + ")"):
                return
            self.browser.click(hud)
            time.sleep(0.6)
        raise AssertionError(f"{self.name}: {name} did not open")

    def close_windows(self) -> None:
        self.browser.ev("window.xlqy_cmd('close');true")
        time.sleep(0.3)

    # Talks

    def talk(self, npc: str, *answers: str, shot: str = "") -> str:
        """Speaks to `npc` and gives the first of `answers` that is left at
        every prompt that offers it, else the first choice. Some
        take things and give the reward without a word."""
        self.browser.activate()
        self.close_windows()
        left = list(answers)
        said: list[str] = []
        target = "entity/npc-spawn/debug-dialogue-showcase/" + npc
        self.browser.ev("window.xlqy_cmd(" + quoted("clickid " + target) + ");true")
        opened, quiet = False, time.monotonic() + 6
        node = None
        while time.monotonic() < quiet:
            dialogue = self.state()["dialogue"]
            if dialogue is None or not dialogue["requires_response"] or dialogue["response_pending"]:
                if opened and dialogue is None:
                    quiet = min(quiet, time.monotonic() + 1.5)
                time.sleep(0.15)
                continue
            if not opened and shot:
                self.shot(shot)
            opened, quiet = True, time.monotonic() + 15
            now = (dialogue["interaction_id"], dialogue["node_id"], dialogue["page"])
            assert now != node, f"{npc} is stuck at {dialogue['text']}"
            node = now
            if dialogue["page"] == 0:
                said.append(dialogue["text"])
            options = dialogue["options"]
            row = next((i for i, o in enumerate(options) if left and left[0] in o), None)
            if row is not None:
                left.pop(0)
                if shot:
                    self.shot(f"{shot}-choice")
            if options and dialogue["kind"] == 6:
                DAILY.select_table_row(self.browser, row or 0, self.actions)
            elif options and DAILY.visible_control(self.browser, f"dialogue.choice.{row or 0}"):
                DAILY.click_dialogue(self.browser, f"dialogue.choice.{row or 0}", self.actions)
            else:
                DAILY.click_dialogue(self.browser, "dialogue.continue", self.actions)
        if not opened:
            last = self.state()["last_action"] or {}
            assert last.get("target_id") == target and last["result"] == "accepted", last
        text = "\n".join(said)
        self.report.setdefault("talks", []).append([self.name, npc, text])
        return text

    # Things

    def use(self, item: str) -> None:
        self.browser.activate()
        DAILY.open_inventory(self.browser)
        cell = self.browser.ev(
            R + ".inventory_state.bag.find(c=>(c.item??c)?.name===" + quoted(item) + ")?.index??null"
        )
        assert cell is not None, f"{self.name} has no {item}"
        self.browser.click(f"inventory.bag.{cell}", secondary=True)
        self.browser.wait(R + ".semantic_ids.includes('inventory.item-menu.action.0')")
        self.browser.click("inventory.item-menu.action.0")

    def hunt(self, monster: str, wanted: dict[str, int]) -> None:
        """Kills `monster` and gathers what it drops until all is there."""
        self.browser.activate()
        self.close_windows()
        kills = 0
        for _ in range(60):
            state = self.state()
            if all(state["bag"].get(item, 0) >= count for item, count in wanted.items()):
                self.report.setdefault("hunts", []).append([self.name, monster, kills])
                return
            DAILY.prepare_target_showcase(
                self.options.backend_url, monster, MAP, MONSTERS_AT_ONCE, state["at"]
            )
            for index in range(MONSTERS_AT_ONCE):
                target = DAILY.showcase_enemy_id(monster, index)
                alive = (
                    "(()=>{const e=" + R + ".entities.find(e=>e.id===" + quoted(target)
                    + ");return !!e&&e.source_hp>0;})()"
                )
                self.browser.wait(alive, 15_000)
                deadline = time.monotonic() + 40
                while self.browser.ev(alive):
                    assert time.monotonic() < deadline, f"{monster} does not die"
                    self.browser.ev("window.xlqy_cmd(" + quoted("clickid " + target) + ");true")
                    time.sleep(1.0)
                kills += 1
                self.pick_up(wanted)
                bag = self.state()["bag"]
                if all(bag.get(item, 0) >= count for item, count in wanted.items()):
                    break
        raise AssertionError(f"{kills} {monster}: {self.state()['bag']} of {wanted}")

    def pick_up(self, wanted: dict[str, int]) -> None:
        for _ in range(12):
            lies = self.browser.ev(
                R + ".entities.filter(e=>" + json.dumps(list(wanted), ensure_ascii=False)
                + ".some(w=>e.name.startsWith(w))&&e.kind!=='npc'&&e.kind!=='enemy'"
                "&&e.kind!=='player').map(e=>e.id)"
            )
            if not lies:
                return
            self.browser.ev("window.xlqy_cmd(" + quoted("clickid " + lies[0]) + ");true")
            time.sleep(0.8)

    # Tasks

    def at(self, quest: str, value: int) -> None:
        self.until(lambda state: state["tasks"].get(quest) == value, f"{quest} at {value}")


class Pair:
    def __init__(self, he: Player, she: Player):
        self.he, self.she = he, she

    def both(self):
        return self.he, self.she

    def other(self, one: Player) -> Player:
        return self.she if one is self.he else self.he

    def team(self) -> None:
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline:
            if len(self.she.state()["members"]) == 2:
                return
            time.sleep(0.5)
        # Whoever was left alone in the team still leads it.
        first = next((one for one in self.both() if one.state()["members"]), self.he)
        second = self.other(first)
        first.browser.activate()
        first.close_windows()
        if not first.state()["members"]:
            first.window("Team", "hud.action.team")
            first.browser.click("team.action.0")
            first.until(lambda state: first.name in state["members"], "a team of one")
            first.close_windows()
        first.window("Nearby", "hud.action.interact")
        players = R + ".window?.nearby?.players"
        named = "(p=>p.name===" + quoted(second.name) + ")"
        first.browser.wait(players + "?.some" + named)
        row = first.browser.ev(players + ".findIndex" + named)
        first.browser.click(f"nearby.player.{row}")
        first.browser.click("nearby.action.0")
        second.browser.activate()
        second.until(
            lambda state: (state["tip"] or {}).get("kind") == "team-invitation", "the invitation"
        )
        second.shot("team-invitation")
        second.browser.click("message-tip.accept")
        for one in self.both():
            one.until(lambda state: len(state["members"]) == 2, "the team of two")
            one.close_windows()

    def leave_team(self, one: Player) -> None:
        one.browser.activate()
        one.close_windows()
        one.window("Team", "hud.action.team")
        one.browser.click("team.action.3")
        one.close_windows()
        self.other(one).until(lambda state: len(state["members"]) < 2, "the team without the other")

    def accept(self, taker: Player, giver: str, quest: str) -> None:
        taker.talk(giver)
        for one in (taker, self.other(taker)):
            one.at(quest, 1)

    def finish(self, taker: Player, giver: str, quest: str) -> None:
        """The hand-in for both, and then each hears the end."""
        taker.talk(giver)
        for one in (taker, self.other(taker)):
            one.at(quest, 2)
        for one in (taker, self.other(taker)):
            one.talk(giver)
            one.at(quest, 3)

    def reward(self, taker: Player, giver: str, quest: str, gold: int, items: dict[str, int], pays=True) -> None:
        taker.talk(giver)
        for one in (taker, self.other(taker)):
            one.at(quest, 2)
        for one in (taker, self.other(taker)):
            before = one.state()
            one.talk(giver, shot=quest)
            one.at(quest, 3)
            time.sleep(1)
            after = one.state()
            got = {item: after["bag"].get(item, 0) - before["bag"].get(item, 0) for item in items}
            paid = after["gold"] - before["gold"]
            told = sum(ONLY_ONCE in line for line in after["chat"])
            one.report.setdefault("rewards", []).append([one.name, quest, paid, got, told])
            wanted = items if pays else {item: 0 for item in items}
            assert got == wanted and paid == (gold if pays else 0), (one.name, quest, paid, got)
            assert pays or told, f"{quest} does not say why it pays nothing"
            one.shot(f"{quest}-after")


def become_a_couple(pair: Pair) -> None:
    he, she = pair.both()
    yes = ("3.", "是的，我愿意")
    asked = he.talk("结缘仙子", *yes, shot="couple")
    assert f"『{she.name}』" in asked, asked
    she.told(f"『{he.name}』愿意和您结为情侣")
    asked = she.talk("结缘仙子", *yes, shot="couple")
    assert f"『{he.name}』" in asked, asked
    he.told("你们两位都答应结为情侣了")
    flowers = he.count("并蒂莲")
    he.talk("结缘仙子", yes[0])
    he.until(lambda state: state["bag"].get("并蒂莲", 0) == flowers - 11, "11 并蒂莲 less")


def plain_life(pair: Pair, pays: bool) -> None:
    he = pair.he
    pair.accept(he, "杨大爷", "感受平淡")
    pair.accept(he, "马贩", "马贩之忧")
    pair.finish(he, "马贩", "马贩之忧")
    items = {"比翼双飞符": 4, "蓝玫瑰": 5, "黑玫瑰": 5}
    pair.reward(he, "杨大爷", "感受平淡", 40, items, pays)


def tie(one: Player, token: str) -> None:
    one.talk("秀姑", "是的", shot="knot")
    one.at("同心同锁", 1)
    one.talk("秀姑")
    one.until(lambda state: state["bag"].get(token, 0) == 1, token)


def make_ready(one: Player, dress: str, token: str) -> None:
    one.talk("珠宝商人", "是的我需要订做", shot="ring")
    one.at("结婚戒指", 1)
    one.talk("裁缝", "订做结婚礼服", shot="dress")
    one.at("结婚礼服", 1)
    one.talk("裁缝", dress)
    one.until(lambda state: state["bag"].get(dress, 0) == 1, dress)
    tie(one, token)


def invite(pair: Pair) -> None:
    he, she = pair.both()
    gold = he.state()["gold"]
    for _ in range(2):
        he.talk("红娘", "1.", shot="invitation")
        time.sleep(1)
        if he.state()["gold"] != gold:
            break
    assert he.state()["gold"] == gold - 10_000, he.state()["gold"]
    she.until(lambda state: state["bag"].get("菊之柬", 0) == 1, "an invitation")


def wed(pair: Pair, rings: int) -> None:
    he, she = pair.both()
    yes = ("1）", "1、是的")
    asked = he.talk("情缘仙子", *yes, shot="wedding")
    assert f"和『{she.name}』结婚" in asked, asked
    she.told(f"『{he.name}』愿意和您结婚")
    asked = she.talk("情缘仙子", *yes, shot="wedding")
    assert f"和『{he.name}』结婚" in asked, asked
    he.told("你们两位都答应结婚了")
    he.talk("情缘仙子", yes[0])
    for item in ("拜天地", "拜恩师", "夫妻对拜", "礼成"):
        he.until(lambda state: state["bag"].get(item, 0) == 1, item)
        # The fireworks of the step before go on for a while.
        for _ in range(40):
            he.use(item)
            time.sleep(1.5)
            if he.count(item) == 0:
                break
        assert he.count(item) == 0, he.state()["last_action"]
        he.shot(item)
    # Does not wait for the last fireworks.
    said = he.talk("情缘仙子", yes[0], shot="married")
    assert "祝贺二位喜结良缘" in said, said
    for one, ring in ((he, "君子"), (she, "淑女")):
        one.until(lambda state: state["bag"].get(ring, 0) == rings, f"{rings} {ring}")
        one.shot("ring")


def wake_the_pet(pair: Pair) -> None:
    she = pair.she
    pair.accept(she, "小破孩", "缘起八戒")
    she.hunt("猪八戒", {"猪八戒的牙": 1})
    pair.finish(she, "小破孩", "缘起八戒")
    pair.accept(she, "小破孩", "天台夺符")
    she.hunt("毒蜂", {"召唤符": 1})
    pair.finish(she, "小破孩", "天台夺符")
    pair.accept(she, "小破孩", "唤醒爱宠")
    she.hunt("蜜蜂", {"蓝色矿石": 10})
    items = {"二生石": 1, "比翼双飞符": 6, "红玫瑰": 10, "黑玫瑰": 5}
    pair.reward(she, "小破孩", "唤醒爱宠", 60, items)


def help_the_runaways(pair: Pair) -> None:
    he = pair.he
    pair.accept(he, "孙冰剑", "兄妹反目")
    pair.finish(he, "孙冰雪", "兄妹反目")
    pair.accept(he, "孙冰雪", "双宿双栖")
    he.hunt("毒蜂", {"疾风符": 6})
    he.hunt("疯羊", {"五雷护身符": 6})
    pair.reward(he, "孙冰雪", "双宿双栖", 40, {"比翼双飞符": 4, "蓝玫瑰": 5, "紫玫瑰": 5})


def find_the_treasure(pair: Pair) -> None:
    he, she = pair.both()
    pair.accept(she, "苏氏", "梦之所托")
    she.hunt("狩猎毒蜂王", {"幻仙紫叶": 1})
    pair.finish(she, "白发老人", "梦之所托")
    pair.accept(she, "白发老人", "鸳鸯二箭")
    pair.leave_team(he)
    she.hunt("蝙蝠", {"鸳箭": 10, "鸯箭": 10})
    she.talk("白发老人", shot="alone")
    she.told("双人任务")
    she.at("鸳鸯二箭", 1)
    pair.team()
    pair.finish(she, "白发老人", "鸳鸯二箭")
    pair.accept(she, "白发老人", "宝藏尽现")
    she.hunt("青翼蝠王", {"金池玉匙": 1})
    pair.reward(she, "白发老人", "宝藏尽现", 600, {"礼花": 5, "星光灿烂": 1, "荧光点点": 1})


def save_the_scholar(pair: Pair) -> None:
    he, she = pair.both()
    pair.accept(he, "萧木", "一往情深")
    pair.finish(he, "萧木", "一往情深")
    pair.accept(he, "萧木", "爱意绵绵")
    pair.finish(he, "彩霞", "爱意绵绵")
    pair.accept(he, "彩霞", "事之缘由")
    pair.finish(he, "凌源", "事之缘由")
    pair.accept(he, "普贤大师", "聚魂灵丹")
    she.reload()
    pair.team()
    she.at("聚魂灵丹", 1)
    he.hunt("黑寡妇", {"聚魂丹": 3, "冰凝滴露": 5})
    pair.finish(he, "普贤大师", "聚魂灵丹")
    pair.accept(he, "小牧", "转危为安")
    pair.finish(he, "小牧", "转危为安")
    pair.accept(he, "小牧", "斩除蝎妖")
    he.hunt("蝎子王", {"重玄晶": 1})
    items = {"礼花": 5, "爆竹": 5, "心心相印": 1, "鸾凤合鸣": 1, "雪纷飞": 1}
    pair.reward(he, "小牧", "斩除蝎妖", 1_200, items)


def divorce(pair: Pair) -> None:
    he = pair.he
    told = he.talk("绝情仙子", "2.", "1.", shot="divorce")
    assert "好感归零" in told, told


def lovers(pair: Pair) -> None:
    become_a_couple(pair)
    plain_life(pair, True)


def married(pair: Pair) -> None:
    make_ready(pair.he, "佳偶天成", "同心锁")
    make_ready(pair.she, "珠联璧合", "同心结")
    invite(pair)
    wed(pair, 1)
    wake_the_pet(pair)
    help_the_runaways(pair)
    find_the_treasure(pair)
    save_the_scholar(pair)
    divorce(pair)


def again(pair: Pair) -> None:
    become_a_couple(pair)
    plain_life(pair, False)


def wed_again(pair: Pair) -> None:
    tie(pair.he, "同心锁")
    tie(pair.she, "同心结")
    wed(pair, 1)


PHASES = {"lovers": lovers, "married": married, "again": again, "wed-again": wed_again}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("--base-url", "--backend-url", "--ws-url", "--asset-base"):
        parser.add_argument(name, required=True)
    parser.add_argument("--phase", choices=PHASES, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve() / options.phase
    options.out = options.out.resolve()
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    report: dict = {"phase": options.phase, "status": "running"}
    he, she = (Player(options, who, report) for who in (HE, SHE))
    began = time.monotonic()
    try:
        he.enter()
        she.enter()
        pair = Pair(he, she)
        pair.team()
        PHASES[options.phase](pair)
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=repr(error), trace=traceback.format_exc())
        for one in (he, she):
            try:
                one.shot("failure")
                report[one.name] = {**one.state(), "chat": one.state()["chat"][-20:]}
                report[one.name]["window"] = one.browser.ev(
                    "(()=>{const r=" + R + ";return {open:r.window.open,tip:r.window.message_tip,"
                    "seen:document.visibilityState,controls:r.semantic_ids.filter(i=>!i.startsWith('hud.'))};})()"
                )
            except Exception as lost:  # the page itself may be gone
                report[one.name] = repr(lost)
        raise
    finally:
        report["seconds"] = round(time.monotonic() - began)
        (options.out / f"{options.phase}.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8"
        )
        for one in (he, she):
            try:
                one.browser.pw("close")
            except RuntimeError:
                pass


if __name__ == "__main__":
    main()
