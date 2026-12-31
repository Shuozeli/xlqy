"""The reward sentence of a quest says what its scripts pay."""

import importlib.util
import re
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/quest_text"))


def load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / f"tools/quest_text/{name}.py")
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


paid, rewards = load("paid"), load("rewards")
SCRIPTS, QUESTS = paid.Scripts(), paid.quests()
ROWS = rewards.rows()
# The script of this one counts its progress under another name.
PAID_BY = {"翻天印": "task\\杭州城\\孙道士的奖励.txt"}
# The window of the first steps has no sentence at all.
SAYS_NOTHING = {"【启缘篇】"}
# Never offered in the game: no script moves them.
NOT_OFFERED = {"仙侣奇缘"}
FESTIVAL = "特殊任务"
GEAR = re.compile("装备|物品|随机")


def ways(quest, ascension=0):
    """Every way of a script that pays and moves this quest."""
    if quest in PAID_BY:
        return SCRIPTS.ways(SCRIPTS.paying[PAID_BY[quest]], ascension)
    return [way for found in SCRIPTS.of(quest, ascension).values() for way in found]


def sentences(quest):
    return [step["reward_text"] for step in QUESTS[quest]["steps"] if step["reward_text"]]


def tidy(text):
    return re.sub("<[^>]*>", " ", text).strip()


@pytest.mark.parametrize("quest", [name for name, task in QUESTS.items() if task["task_type"] != FESTIVAL])
def test_every_number_of_a_sentence_is_paid(quest):
    # Arrange
    if quest in NOT_OFFERED:
        pytest.skip("not offered")
    promises = [(paid.promised(text), text) for text in sentences(quest)]

    for (exp, others), text in promises:
        if not any(exp) and not any(others):
            continue
        # The four numbers of a loop quest: up to the first ascension, 2nd, 3rd, 4th.
        # A single number holds for whoever may take the quest.
        for ascension, amount in enumerate(exp, start=1) if len(exp) > 1 else [(None, exp[0])]:
            # Act
            who = paid.ASCENSIONS if ascension is None else [ascension]
            pays = [way.pay for one in who for way in ways(quest, one)]

            # Assert
            assert [amount, *others] in pays or "二选一" in text and pays, f"{quest}: {tidy(text)}, paid {pays[:4]}"


@pytest.mark.parametrize("quest", [name for name, task in QUESTS.items() if task["task_type"] != FESTIVAL])
def test_whatever_is_paid_and_given_is_in_the_sentence(quest):
    # Arrange
    text = " ".join(sentences(quest))

    # Act
    promised = [[exp[0], *others] for exp, others in map(paid.promised, sentences(quest))]
    own = [way for one in paid.ASCENSIONS for way in ways(quest, one) if way.pay in promised]
    kept = {(item, count) for way in own for item, count in way.gifts if item not in SCRIPTS.quest_items}
    silent = [way.pay for way in ways(quest) if way.pay[0] or way.pay[1]]

    # Assert
    assert text or not silent or quest in SAYS_NOTHING, f"{quest} pays {silent[:2]} and says nothing"
    for item, count in kept:
        written = re.search(re.escape(item) + r"\D{0,2}(\d+)", text)
        if written:
            assert (item, int(written.group(1))) in kept, f"{quest} gives {count} {item}: {tidy(text)}"
        else:
            assert GEAR.search(text), f"{quest} gives {item} and does not say so: {tidy(text)}"


@pytest.mark.parametrize("row", ROWS, ids=lambda row: row["quest"])
def test_the_corrected_sentences_are_in_the_data(row):
    # Arrange
    chinese, english = rewards.sentence(row, rewards.glossary())

    # Act
    shown = [step["reward_text"] for step in QUESTS[row["quest"]]["steps"]]

    # Assert
    assert chinese in shown
    assert re.findall(r"\d+", chinese.replace("二", "").split("（未飞升")[0]) or "nothing" in row or "ends_with" in row
    assert not re.search("[一-鿿]", english)


def test_the_quest_that_is_paid_with_another_names_the_right_one():
    for row in ROWS:
        if "ends_with" in row:
            # Act
            together = [way for way in ways(row["ends_with"]) if row["quest"] in way.quests]

            # Assert
            assert together, row["quest"]
