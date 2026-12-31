"""The commands that only ask something (`answers.toml`): each of them must be
seen to show its answer in a test."""

from __future__ import annotations

import tomllib
from pathlib import Path

from code_facts import Facts
from feature_list import HOME, Feature, resolve
from rust_source import Token, close_of, is_ident, is_punct, paths, tokenize

ANSWERS = f"{HOME}/answers.toml"
FIELDS = {"shows": str, "events": list, "tests": list}


def only_asks(command: str) -> bool:
    """By its name; one that is named otherwise is added to the file by hand."""
    return "Inspect" in command.split("::")[-1]


def body_of(text: str, name: str) -> tuple[Token, ...] | None:
    """The body of the test `name`; None when there is no such test."""
    tokens = tokenize(text)
    for i, token in enumerate(tokens):
        if not (is_ident(tokens, i, "fn") and is_ident(tokens, i + 1, name)):
            continue
        # `#[test] fn` or `#[tokio::test] async fn`
        before = [t.text for t in tokens[max(0, i - 4) : i] if t.text != "async"]
        if before[-2:] != ["test", "]"]:
            return None
        start = next(at for at in range(i, len(tokens)) if is_punct(tokens, at, "{"))
        return tuple(tokens[start : close_of(tokens, start)])
    return None


def _holds(body: tuple[Token, ...], words: str) -> bool:
    wanted = [t.text for t in tokenize(words)]
    texts = [t.text for t in body]
    return any(texts[i : i + len(wanted)] == wanted for i in range(len(texts)))


def answer_errors(features: list[Feature], facts: Facts, root: Path) -> list[str]:
    path = root / ANSWERS
    rows = tomllib.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}
    errors: list[str] = []
    asked = {leaf.path for top in facts.commands.values() for leaf in top.leaves() if only_asks(leaf.path)}
    for command in sorted(asked - set(rows)):
        errors.append(f"ClientCommand::{command} only asks something: say in {ANSWERS} where its answer is shown.")

    for command, row in rows.items():
        where = f"{ANSWERS}: {command}"
        if resolve(facts.commands, command)[0] is None:
            errors.append(f"{where}: there is no such ClientCommand any more: correct the name or remove it.")
        if set(row) != set(FIELDS) or not all(row[key] and isinstance(row[key], kind) for key, kind in FIELDS.items()):
            errors.append(f"{where}: it needs {', '.join(FIELDS)} and nothing else.")
            continue
        unseen = set(row["events"])
        for test in row["tests"]:
            file, _, name = test.partition("::")
            body = body_of((root / file).read_text(encoding="utf-8"), name) if (root / file).is_file() else None
            if body is None:
                errors.append(f"{where}: there is no test {test}: correct it.")
                continue
            if not _holds(body, row["shows"]):
                errors.append(f"{where}: the test {name} never looks at {row['shows']}: let it check what the player sees.")
            for event in row["events"]:
                node, _ = resolve(facts.events, event)
                if node and any(variant == event.split("::")[-1] for _, variant, _ in paths(body, node.enum)):
                    unseen.discard(event)
        for event in sorted(unseen):
            errors.append(f"{where}: no test here presses UiEvent::{event}: add it to one that looks at {row['shows']}.")

    for f in features:
        asks = [command for command in f.desktop_commands if command in rows]
        ways = {event for event in f.desktop_events if not event.split("::")[-1].startswith("Select")}
        listed = {command: set(rows[command].get("events", [])) for command in asks}
        for command in asks:
            if ways and not ways & listed[command]:
                errors.append(f"{f.file}: {f.id}: none of its desktop_events is in [{command}] of {ANSWERS}: add it there.")
        if asks and set(asks) == set(f.desktop_commands):
            for event in sorted(ways - set().union(*listed.values())):
                errors.append(f"{f.file}: {f.id}: UiEvent::{event} is in no list of {ANSWERS}: add it with its test.")
    return errors
