"""tools/client_features: the source readers and the rules of the feature list."""

from __future__ import annotations

import sys
import textwrap
from pathlib import Path

import pytest

TOOL = Path(__file__).resolve().parents[1] / "client_features"
sys.path.insert(0, str(TOOL))

import answers  # noqa: E402
import check  # noqa: E402
import code_facts  # noqa: E402
import code_report  # noqa: E402
import feature_list  # noqa: E402
import godot_source  # noqa: E402
import rust_source  # noqa: E402

EVENTS = """
    use crate::social::SocialAct;

    /// A comment with `enum UiEvent { Fake }` and an open brace {
    #[derive(Clone, Debug)]
    pub enum UiEvent {
        /* block { /* nested */ } Ghost, */
        OpenWindow(WindowId),
        #[cfg(feature = "extra")]
        Sort,
        Drop { slot: u8, why: Option<(u8, u8)> },
        Social(Box<SocialAct>),
        Tick,
    }
"""
SOCIAL = """
    pub enum SocialAct { Invite(String), Kick { index: usize } }

    #[cfg(test)]
    mod tests { enum SocialAct { OnlyInTests } }
"""
MODEL = "pub enum WindowId { Bag, Team }\n"
COMMANDS = """
    pub enum ClientCommand {
        SortBag,
        DropItem { slot: u8 },
        ItemCommand { command: u8 },
        Team(TeamCommand),
    }
    pub enum TeamCommand { Invite { name: String }, Kick }
"""
SESSION = "pub enum SessionEvent { Login }\n"
BRIDGE = """
    pub fn apply(cmd: MobileCmd) {
        match cmd.verb.as_str() {
            // "commented_out" => {}
            "sort" => ui_events.push(ui::UiEvent::Sort),
            "drop" | "discard" => {
                if cmd.arg == "}" {
                    return;
                }
                actions.push_typed(xlqy_app::ClientCommand::DropItem {
                    slot: 1,
                });
            }
            "invite" => actions.push_typed(ClientCommand::Team(TeamCommand::Invite { name: cmd.arg })),
            "unused" => {}
            _ => {}
        }
    }
"""
SCRIPT = """
    # UIKit.act("in_a_comment")
    func _ready():
        UIKit.act("sort")
        b.pressed.connect(func() -> void: UIKit.act("drop" if bag else "discard", "", 1))
        UIKit.act("invite", who)
"""
INTERNAL = """
    [choices]
    WindowId = "which window"

    [ui_events]
    Tick = "a timer"

    [client_commands]
    ItemCommand = "kept for an old server"

    [unused_phone_verbs]
    unused = "no button yet"
"""
BAG = """
    title = "背包"

    [[feature]]
    id = "bag.sort"
    name = "整理"
    desktop = "背包 → 整理"
    desktop_events = ["OpenWindow::Bag", "Sort"]
    desktop_commands = ["SortBag"]
    phone = "背包 → 整理"
    phone_verbs = ["sort"]
    phone_commands = ["SortBag"]
    status = "same"
    tests = ["mobile/test/bag.test.ts"]

    [[feature]]
    id = "bag.drop"
    name = "丢弃 | 物品"
    desktop = "拖到地上"
    desktop_events = ["Drop"]
    desktop_commands = ["DropItem"]
    phone = "背包 → 丢弃"
    phone_verbs = ["drop", "discard"]
    phone_commands = ["DropItem"]
    status = "different"
    note = "手机不确认"
"""
TEAM = """
    [[feature]]
    id = "team.invite"
    name = "邀请组队"
    window = "Team"
    desktop = "队伍 → 邀请"
    desktop_events = ["Social::Invite"]
    desktop_commands = ["Team::Invite"]
    phone = "附近 → 组队"
    phone_verbs = ["invite"]
    phone_commands = ["Team"]
    status = "same"

    [[feature]]
    id = "team.kick"
    name = "踢出"
    desktop = "队伍 → 踢出"
    desktop_events = ["Social::Kick"]
    desktop_commands = ["Team::Kick"]
    phone = ""
    status = "missing"
    note = "手机没有按钮"
"""
FILES = {
    code_facts.EVENT_FILE: EVENTS,
    f"{code_facts.CORE}/social.rs": SOCIAL,
    code_facts.WINDOW_FILE: MODEL,
    code_facts.COMMAND_FILE: COMMANDS,
    code_facts.SESSION_FILE: SESSION,
    code_facts.DISPATCHER: BRIDGE,
    f"{code_facts.SCRIPTS}/Main.gd": SCRIPT,
    feature_list.INTERNAL: INTERNAL,
    f"{feature_list.LIST}/bag.toml": BAG,
    f"{feature_list.LIST}/team.toml": TEAM,
    "mobile/test/bag.test.ts": "",
}


def put(root: Path, relative: str, text: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(textwrap.dedent(text), encoding="utf-8")


def change(root: Path, relative: str, old: str, new: str) -> None:
    text = (root / relative).read_text(encoding="utf-8")
    assert old in text, f"{old!r} is not in the fixture {relative}"
    (root / relative).write_text(text.replace(old, new, 1), encoding="utf-8")


def errors_of(root: Path) -> list[str]:
    return check.check(root)[0]


@pytest.fixture
def repo(tmp_path: Path) -> Path:
    """A small repository whose list, accepted ids and document are all right."""
    for relative, text in FILES.items():
        put(tmp_path, relative, text)
    (tmp_path / "docs").mkdir()
    assert check.main(["--root", str(tmp_path), "--accept", "--write-doc"]) == 0
    return tmp_path


# --- reading the source -------------------------------------------------------


def test_enum_reader_skips_comments_attributes_and_test_modules(repo: Path):
    # Act
    facts = code_facts.collect(repo, {"WindowId"})

    # Assert
    names = [leaf.path for top in facts.events.values() for leaf in top.leaves()]
    assert names == ["OpenWindow", "Sort", "Drop", "Social::Invite", "Social::Kick", "Tick"]
    assert list(facts.windows) == ["Bag", "Team"]


def test_bridge_reader_takes_alternatives_and_multi_line_arms(repo: Path):
    # Act
    verbs = code_facts.collect(repo, {"WindowId"}).verbs

    # Assert
    assert list(verbs) == ["sort", "drop", "discard", "invite", "unused"]
    assert verbs["sort"].commands == set()
    assert verbs["discard"].commands == {"DropItem"}
    assert verbs["invite"].commands == {"Team::Invite"}


def test_rust_reader_is_not_confused_by_raw_strings_chars_and_lifetimes():
    # Arrange
    source = 'fn f<\'a>(x: &\'a str) { let b = \'{\'; let r = r#"a " }"#; let e = "\\"}"; }'

    # Act
    tokens = rust_source.tokenize(source)

    # Assert
    start = next(i for i, t in enumerate(tokens) if t.kind == "punct" and t.text == "{")
    assert rust_source.close_of(tokens, start) in (len(tokens) - 1, len(tokens))
    assert [t.text for t in tokens if t.kind == "str"][0] == 'a " }'


def scan(tmp_path: Path, script: str) -> godot_source.Scripts:
    put(tmp_path, "Main.gd", script)
    return godot_source.scan([tmp_path / "Main.gd"])


def test_script_reader_follows_variables_and_wrapper_functions(tmp_path: Path):
    # Act
    scripts = scan(
        tmp_path,
        """
        func go(flag):
            var verb := "open" if flag else "close"
            UIKit.act(verb, "x")
            _send("fire")

        func _send(what: String) -> void:
            UIKit.act(what)
        """,
    )

    # Assert
    assert set(scripts.calls) == {"open", "close", "fire"}
    assert scripts.doubtful == []


def test_script_reader_reports_a_verb_it_cannot_read(tmp_path: Path):
    # Act
    scripts = scan(tmp_path, 'const TABLE := ["open"]\nfunc go(i):\n    UIKit.act(TABLE[i])\n')

    # Assert
    assert "open" not in scripts.calls
    assert "open" in scripts.doubtful_literals
    assert len(scripts.doubtful) == 1 and "Main.gd:3" in scripts.doubtful[0]


# --- the rules ------------------------------------------------------------------


def test_a_complete_list_passes(repo: Path):
    # Act
    errors = errors_of(repo)

    # Assert
    assert errors == []


BAG_FILE = f"{feature_list.LIST}/bag.toml"
TEAM_FILE = f"{feature_list.LIST}/team.toml"
MAIN = f"{code_facts.SCRIPTS}/Main.gd"


@pytest.mark.parametrize(
    ("file", "old", "new", "expected"),
    [
        # The code grew and the list did not.
        (code_facts.EVENT_FILE, "Tick,", "Tick, Foo,", "UiEvent::Foo is in no entry: add it to"),
        (f"{code_facts.CORE}/social.rs", "Invite(String),", "Invite(String), Block,", "UiEvent::Social::Block is in no entry"),
        (code_facts.COMMAND_FILE, "SortBag,", "SortBag, Fly,", "ClientCommand::Fly is in no entry"),
        (code_facts.WINDOW_FILE, "Team }", "Team, Mail }", "WindowId::Mail is in no entry"),
        (code_facts.DISPATCHER, '"unused" =>', '"unused" => {} "fly" =>', "The phone verb fly"),
        (MAIN, 'act("sort")', 'act("sort")\n    UIKit.act("typo")', 'act("typo"), which the phone bridge does not handle'),
        # The list names something the code does not have.
        (BAG_FILE, '"Sort"]', '"Sort", "Invite"]', "there is no UiEvent::Invite in the code"),
        (BAG_FILE, '"Sort"]', '"Sort", "Invite"]', "Did you mean Social::Invite?"),
        (BAG_FILE, '["SortBag"]', '["SortBagg"]', "there is no ClientCommand::SortBagg"),
        (BAG_FILE, '["sort"]', '["sort", "fly"]', "the phone has no verb fly"),
        (TEAM_FILE, '"Team"', '"Teams"', "there is no WindowId::Teams"),
        (MAIN, 'act("sort")', "pass", 'no script in mobile/godot/scripts calls act("sort")'),
        # The entry is not well formed.
        (TEAM_FILE, "team.kick", "bag.sort", "this id is already used in"),
        (BAG_FILE, '"bag.sort"', '"Sort"', "an id is <area>.<name>"),
        (BAG_FILE, 'status = "same"', 'status = "equal"', "status 'equal' is not valid"),
        (BAG_FILE, 'status = "same"', 'status = "same"\nstate = "x"', "'state' is not a field of the format"),
        (BAG_FILE, 'name = "整理"\n', "", "name is missing"),
        (BAG_FILE, 'note = "手机不确认"', "", "status different needs a note"),
        (TEAM_FILE, 'note = "手机没有按钮"', "", "status missing needs a note"),
        (TEAM_FILE, 'phone = ""', 'phone = "队伍"', "status is missing but phone says how to reach it"),
        (BAG_FILE, "mobile/test/bag.test.ts", "mobile/test/gone.test.ts", "mobile/test/gone.test.ts does not exist"),
        (BAG_FILE, 'phone_commands = ["SortBag"]', "phone_commands = []", "the desktop sends SortBag and the phone sends nothing"),
        (BAG_FILE, 'phone_commands = ["DropItem"]', 'phone_commands = ["SortBag"]', "sends DropItem but phone_commands says SortBag"),
        # The exceptions are out of date.
        (feature_list.INTERNAL, "Tick =", "Tock =", "Tock in [ui_events] is not in the code any more"),
        (feature_list.INTERNAL, "Tick =", 'Sort = "x"\nTick =', "Sort in [ui_events] is named by a feature entry"),
        (feature_list.INTERNAL, '"a timer"', '""', "Tick in [ui_events] has no reason"),
        (feature_list.INTERNAL, "WindowId =", 'Old = "x"\nWindowId =', "Old in [choices] is not inside any UiEvent"),
        (MAIN, 'act("sort")', 'act("sort")\n    UIKit.act("unused")', "unused is in [unused_phone_verbs] but"),
    ],
)
def test_one_mistake_is_reported(repo: Path, file: str, old: str, new: str, expected: str):
    # Arrange
    change(repo, file, old, new)

    # Act
    errors = errors_of(repo)

    # Assert
    assert any(expected in line for line in errors), errors


LOOK_TEST = "client/crates/core/src/look_tests.rs"
LOOK = f"""
    ["Team::Inspect"]
    shows = "WindowId::Team"
    events = ["Social::Look"]
    tests = ["{LOOK_TEST}::a_look_opens_the_window"]
"""


@pytest.fixture
def asking(repo: Path) -> Path:
    """`repo` with a button that only asks, and the test that sees its answer."""
    change(repo, f"{code_facts.CORE}/social.rs", "Invite(String),", "Invite(String), Look,")
    change(repo, code_facts.COMMAND_FILE, "Kick }", "Kick, Inspect }")
    change(repo, TEAM_FILE, '"Social::Kick"]', '"Social::Kick", "Social::Look"]')
    change(repo, TEAM_FILE, '"Team::Kick"]', '"Team::Kick", "Team::Inspect"]')
    put(repo, answers.ANSWERS, LOOK)
    put(repo, LOOK_TEST, """
        #[test]
        fn a_look_opens_the_window() {
            press(UiEvent::Social(SocialAct::Look));
            assert!(model.is_open(WindowId::Team));
        }
    """)
    assert errors_of(repo) == []
    return repo


@pytest.mark.parametrize(
    ("file", "old", "new", "expected"),
    [
        (answers.ANSWERS, "Team::Inspect", "Team::Kick", "ClientCommand::Team::Inspect only asks something"),
        (answers.ANSWERS, "Team::Inspect", "Team::Gone", "there is no such ClientCommand any more"),
        (answers.ANSWERS, 'shows = "WindowId::Team"', "", "it needs shows, events, tests"),
        (answers.ANSWERS, "::a_look", "::another_look", "there is no test"),
        (answers.ANSWERS, "Social::Look", "Social::Kick", "no test here presses UiEvent::Social::Kick"),
        (LOOK_TEST, "#[test]", "", "there is no test"),
        # It only checks what is sent: the button that did nothing in 3.0.6.
        (LOOK_TEST, "assert!(model.is_open(WindowId::Team))", "assert_eq!(sent, 1)", "never looks at WindowId::Team"),
        (LOOK_TEST, "SocialAct::Look", "SocialAct::Kick", "no test here presses UiEvent::Social::Look"),
        (TEAM_FILE, '"Team::Kick", "Team::Inspect"', '"Team::Inspect"', "UiEvent::Social::Kick is in no list"),
    ],
)
def test_a_button_that_asks_must_be_seen_to_show_the_answer(asking: Path, file: str, old: str, new: str, expected: str):
    # Arrange
    change(asking, file, old, new)

    # Act
    errors = errors_of(asking)

    # Assert
    assert any(expected in line for line in errors), errors


def test_a_note_allows_different_commands_behind_the_same_feature(repo: Path):
    # Arrange
    change(repo, BAG_FILE, 'desktop_commands = ["SortBag"]', 'desktop_commands = []\nnote = "Same result."')

    # Act
    errors = errors_of(repo)

    # Assert
    assert errors == []


def test_a_verb_behind_an_unreadable_call_is_a_note_not_an_error(repo: Path):
    # Arrange
    change(repo, MAIN, 'act("sort")', 'act(["sort"][i])')

    # Act
    errors, warnings = check.check(repo)

    # Assert
    assert errors == []
    assert any("sort is only sent through a call this tool cannot read" in line for line in warnings)


def test_a_verb_argument_must_be_sent_by_a_script(repo: Path):
    # Arrange
    change(repo, code_facts.DISPATCHER, '"unused" => {}', '"unused" => {} "file" => match cmd.arg.as_str() { "in" => {} "out" => {} _ => {} }')
    change(repo, MAIN, 'act("sort")', 'act("sort")\n    UIKit.act("file", "in")')
    change(repo, BAG_FILE, '["sort"]', '["sort", "file:in", "file:out", "file:up"]')

    # Act
    errors = errors_of(repo)

    # Assert
    assert [line for line in errors if "file:in" in line] == []
    assert any('calls act("file:out")' in line for line in errors)
    assert any("file does not know 'up'" in line for line in errors)


# --- accepted differences -------------------------------------------------------


def test_a_new_difference_fails_until_it_is_accepted(repo: Path):
    # Arrange
    change(repo, BAG_FILE, 'status = "same"', 'status = "different"\nnote = "x"')

    # Act
    errors = errors_of(repo)

    # Assert
    assert any("bag.sort is different on the phone and nobody accepted that" in line for line in errors)


def test_a_difference_that_becomes_missing_fails(repo: Path):
    # Arrange
    change(repo, BAG_FILE, 'status = "different"', 'status = "missing"')

    # Act
    errors = errors_of(repo)

    # Assert
    assert any("bag.drop is missing on the phone and nobody accepted that" in line for line in errors)


def test_a_closed_difference_must_leave_the_accepted_file(repo: Path):
    # Arrange
    change(repo, BAG_FILE, 'status = "different"', 'status = "same"')

    # Act
    errors = errors_of(repo)

    # Assert
    assert any("bag.drop is now same, not different" in line for line in errors)


def test_accept_rewrites_the_file_from_the_list(repo: Path):
    # Arrange
    change(repo, BAG_FILE, 'status = "different"', 'status = "same"')

    # Act
    code = check.main(["--root", str(repo), "--accept"])

    # Assert
    text = (repo / feature_list.ACCEPTED).read_text(encoding="utf-8")
    assert code == 0
    assert '"team.kick"' in text and "bag.drop" not in text


# --- document and command line -------------------------------------------------


def test_document_puts_missing_before_different_and_escapes_cells(repo: Path):
    # Act
    text = (repo / feature_list.DOCUMENT).read_text(encoding="utf-8")

    # Assert
    assert "请勿手改" in text
    assert "| 背包 | 2 | 1 | 1 | 0 | 0 | 0 | 1 |" in text
    assert "| **合计** | **4** | **2** | **1** | **1** |" in text
    assert text.index("手机没有的功能（1）") < text.index("手机有、但不一样的功能（1）") < text.index("## 完整列表")
    assert "丢弃 \\| 物品" in text


def test_a_stale_document_fails(repo: Path):
    # Arrange
    change(repo, BAG_FILE, "背包 → 整理", "背包 → 一键整理")

    # Act
    errors = errors_of(repo)

    # Assert
    assert errors == [
        "docs/client-features.md is out of date: "
        "run uv run tools/client_features/check.py --write-doc and commit the result."
    ]


def test_the_check_exits_with_an_error_and_writes_nothing(repo: Path, capsys: pytest.CaptureFixture[str]):
    # Arrange
    (repo / feature_list.ACCEPTED).unlink()
    (repo / feature_list.DOCUMENT).unlink()
    before = sorted(repo.rglob("*"))

    # Act
    code = check.main(["--root", str(repo)])

    # Assert
    assert code == 1
    assert "2 problems." in capsys.readouterr().out
    assert sorted(repo.rglob("*")) == before


def test_moved_source_is_a_plain_error(repo: Path, capsys: pytest.CaptureFixture[str]):
    # Arrange
    change(repo, code_facts.EVENT_FILE, "pub enum UiEvent", "pub enum Renamed")

    # Act
    code = check.main(["--root", str(repo)])

    # Assert
    assert code == 1
    assert "has no `enum UiEvent`" in capsys.readouterr().out


# --- code report ----------------------------------------------------------------


def test_report_counts_built_events_and_not_matched_ones(repo: Path):
    # Arrange
    put(
        repo,
        f"{code_report.DESKTOP}/ui.rs",
        """
        use crate::SocialAct::*;
        fn draw(frame: &mut Frame) {
            frame.push(UiEvent::Sort);
            frame.push(UiEvent::OpenWindow(WindowId::Bag));
            frame.push(UiEvent::Social(Box::new(Invite(name))));
        }
        fn watch(event: &UiEvent) {
            match event {
                UiEvent::Drop { .. } if ready => {}
                _ => {}
            }
            if matches!(event, UiEvent::Tick) {}
        }
        """,
    )

    # Act
    missing = code_report.never_raised(repo, code_facts.collect(repo, {"WindowId"}))

    # Assert
    assert missing == ["Drop", "Social::Kick", "Tick"]
