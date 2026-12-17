"""What the code alone says about the two clients: leads to read, not errors.

* UiEvents the desktop never raises (a missing button, or an unused variant);
* phone verbs and verb arguments no script sends, and test-only verbs without an arm;
* phone verbs that send a ClientCommand the shared reducer also sends, so the
  reducer's checks, confirmations and messages are skipped on the phone.
"""

from __future__ import annotations

from pathlib import Path

from code_facts import APP, BRIDGE, CORE, Facts, Name, action_commands
from rust_source import arms, close_of, is_ident, is_pattern, is_punct, is_test_file, match_blocks, parents, paths, read

DESKTOP = "client/src"
# Files that build events from test or console text, not from a player's input.
NOT_PLAYER_INPUT = (f"{CORE}/text.rs", f"{CORE}/sim.rs", f"{DESKTOP}/platform/native/screenshot_probe")
DISPATCH = (f"{DESKTOP}/action_dispatch.rs", f"{APP}/command/from_ui_verb.rs", f"{APP}/command/dialogue.rs")


def _sources(root: Path, folder: str):
    for path in sorted((root / folder).rglob("*.rs")):
        relative = str(path.relative_to(root))
        if not is_test_file(path.relative_to(root / folder)) and not relative.startswith(NOT_PLAYER_INPUT):
            yield path


def built_variants(root: Path, names: set[str], folders: tuple[str, ...]) -> set[tuple[str, str]]:
    """(enum, variant) pairs these folders build, not only match on."""
    built = set()
    for folder in folders:
        for path in _sources(root, folder):
            text = path.read_text(encoding="utf-8")
            if not any(f"{name}" in text for name in names):
                continue
            tokens = read(path)
            around = parents(tokens)
            alias = {}
            for i in range(1, len(tokens) - 1):
                if is_ident(tokens, i, "as") and tokens[i - 1].text in names and tokens[i + 1].kind == "ident":
                    alias[tokens[i + 1].text] = tokens[i - 1].text
            for owner in (names & {t.text for t in tokens if t.kind == "ident"}) | set(alias):
                for after, variant, _ in paths(tokens, owner):
                    if variant == "ALL" or not is_pattern(tokens, around, after):
                        built.add((alias.get(owner, owner), variant))
            # `use Action::*;`: every later bare variant name counts as built.
            for i in range(len(tokens) - 4):
                if tokens[i].text in names and is_punct(tokens, i + 1, "::") and is_punct(tokens, i + 2, "*"):
                    built |= {(tokens[i].text, t.text) for t in tokens[i + 3:] if t.kind == "ident"}
            # `impl Action { fn rows() { [Self::Team, ...] } }`: a menu that lists itself.
            for i in range(len(tokens) - 2):
                if is_ident(tokens, i, "impl") and tokens[i + 1].text in names and is_punct(tokens, i + 2, "{"):
                    end = close_of(tokens, i + 2)
                    for after, variant, _ in paths(tokens[:end], "Self"):
                        if after > i and not is_pattern(tokens, around, after):
                            built.add((tokens[i + 1].text, variant))
    return built


def never_raised(root: Path, facts: Facts) -> list[str]:
    names: set[str] = set()

    def walk(level: dict[str, Name]) -> None:
        for node in level.values():
            names.add(node.enum)
            walk(node.inner)

    walk(facts.events)
    built = built_variants(root, names, (DESKTOP, CORE))
    missing = []

    def visit(level: dict[str, Name]) -> None:
        for node in level.values():
            if (node.enum, node.path.split("::")[-1]) not in built and (node.enum, "ALL") not in built:
                missing.append(node.path)
            else:
                visit(node.inner)

    visit(facts.events)
    return missing


def reducer_commands(root: Path) -> set[str]:
    """ClientCommands the shared reducer can send, as `Name` or `Team::Name`."""
    verbs: set[str] = set()
    actions: set[str] = set()
    for path in _sources(root, CORE):
        text = path.read_text(encoding="utf-8")
        if "ServerAction" not in text and "act(" not in text:
            continue
        tokens = read(path)
        verbs |= {t.text for t in tokens if t.kind == "str"}
        actions |= {name for _, name, _ in paths(tokens, "ServerAction")}
    found = set().union(*(commands for name, commands in action_commands(root).items() if name in actions), set())
    for relative in DISPATCH:
        path = root / relative
        if not path.is_file():
            continue
        tokens = read(path)
        for scrutinee in (("action",), ("verb", ".", "as_str", "(", ")")):
            for span in match_blocks(tokens, scrutinee):
                for arm in arms(tokens, span):
                    if not verbs.intersection(arm.strings):
                        continue
                    found |= {name for _, name, _ in paths(arm.body, "ClientCommand")}
                    found |= {f"Team::{name}" for _, name, _ in paths(arm.body, "TeamCommand")}
    return found


def test_only_verbs(root: Path, facts: Facts) -> list[str]:
    """Verbs the bridge queues itself (test server) although no arm handles them."""
    unknown = []
    for path in _sources(root, BRIDGE):
        tokens = read(path)
        for i in range(len(tokens) - 2):
            if is_ident(tokens, i, "enqueue_mobile_cmd") and is_punct(tokens, i + 1, "(") and tokens[i + 2].kind == "str":
                if tokens[i + 2].text not in facts.verbs:
                    unknown.append(f"{tokens[i + 2].text} ({path.relative_to(root)}:{tokens[i].line})")
    return unknown


def unsent_arguments(facts: Facts) -> list[str]:
    """`verb:argument` pairs an arm compares with, while every call is known and none sends it."""
    out = []
    for verb in facts.verbs.values():
        calls = facts.scripts.calls.get(verb.name, [])
        if not calls or not all(c.argument_known for c in calls):
            continue
        tokens = list(verb.body)
        sent = set().union(*(c.argument for c in calls))
        for span in match_blocks(tokens, ("cmd", ".", "arg", ".", "as_str", "(", ")")):
            for arm in arms(tokens, span):
                out += [f"{verb.name}:{text}" for text in arm.strings if text not in sent]
    return out


def render(root: Path, facts: Facts) -> str:
    lines = ["# UiEvents the desktop never raises"]
    lines += [f"- {name}" for name in never_raised(root, facts)] or ["- none"]
    lines += ["", "# Phone verbs no script calls"]
    lines += [f"- {v.name} ({v.file}:{v.line})" for v in facts.verbs.values() if v.name not in facts.scripts.calls]
    lines += ["", "# Phone verb arguments no script sends"]
    lines += [f"- {name}" for name in unsent_arguments(facts)] or ["- none"]
    lines += ["", "# Verbs the test server queues that no arm handles"]
    lines += [f"- {name}" for name in test_only_verbs(root, facts)] or ["- none"]
    lines += ["", "# Script calls this tool cannot read"]
    lines += [f"- {line}" for line in facts.scripts.doubtful] or ["- none"]
    shared = reducer_commands(root)
    direct = [v for v in facts.verbs.values() if v.commands]
    lines += ["", "# Phone verbs that send a command the shared reducer also sends"]
    lines += [f"- {v.name}: {', '.join(sorted(v.commands & shared))}" for v in direct if v.commands & shared]
    lines += ["", "# Phone verbs that send a command the shared reducer never sends"]
    lines += [f"- {v.name}: {', '.join(sorted(v.commands - shared))}" for v in direct if v.commands - shared]
    return "\n".join(lines)
