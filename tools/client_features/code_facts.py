"""What the source code says a player can do, for both clients.

Desktop: `enum UiEvent` with the action enums inside it, `enum SessionEvent`
(`Session::...`), `enum ClientCommand` and `enum WindowId`. Phone: the arms of
`match cmd.verb.as_str()` in the Godot bridge and the `act()` calls of the
GDScript files.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from pathlib import Path

import godot_source
from rust_source import (
    Arm,
    Enum,
    SourceError,
    Token,
    Variant,
    arms,
    close_of,
    enums,
    is_ident,
    is_punct,
    is_test_file,
    match_blocks,
    paths,
    read,
    split_top,
)

CORE = "client/crates/core/src"
APP = "client/crates/app/src"
BRIDGE = "client/crates/godot-client/src"
DISPATCHER = f"{BRIDGE}/mobile_commands_impl/mod.rs"
SETTINGS = f"{BRIDGE}/assistant_commands.rs"
SETTINGS_VERB = "assistant_set"
SCRIPTS = "mobile/godot/scripts"
PAGES = "client/crates/godot-client/src/v3_pages"
EVENT_FILE = f"{CORE}/event.rs"
COMMAND_FILE = f"{APP}/command/model.rs"
SESSION_FILE = f"{APP}/session/event.rs"
WINDOW_FILE = f"{CORE}/model.rs"
WRAPPERS = ("Box", "Option", "Vec", "Arc", "Rc")
HELPERS = {"push_move_item": "MoveItem"}  # bridge helpers that send a command


@dataclass
class Name:
    """One enum variant; `inner` holds the variants of the enum it carries."""

    path: str
    enum: str
    line: int
    inner: dict[str, "Name"] = field(default_factory=dict)
    choices: frozenset[str] = frozenset()  # allowed last parts, never required

    def leaves(self) -> list["Name"]:
        if not self.inner:
            return [self]
        return [leaf for child in self.inner.values() for leaf in child.leaves()]


@dataclass
class Verb:
    name: str
    file: str
    line: int
    body: tuple[Token, ...]
    arguments: frozenset[str]  # string literals the arm compares with
    commands: frozenset[str] = frozenset()  # ClientCommands it sends itself


@dataclass
class Facts:
    events: dict[str, Name]
    session: dict[str, Name]
    commands: dict[str, Name]
    windows: dict[str, int]
    verbs: dict[str, Verb]
    scripts: godot_source.Scripts
    used_choices: set[str]


class EnumIndex:
    """Every enum of the shared crates, looked up by the path the code writes."""

    def __init__(self, roots: list[Path]) -> None:
        self.by_name: dict[str, list[tuple[tuple[str, ...], Enum]]] = {}
        for root in roots:
            for path in sorted(root.rglob("*.rs")):
                if is_test_file(path.relative_to(root)) or not re.search(
                    r"\benum\s+\w", path.read_text(encoding="utf-8")
                ):
                    continue
                parts = path.relative_to(root).with_suffix("").parts
                module = tuple(p for p in parts if p not in ("mod", "lib"))
                for found in enums(read(path), path):
                    self.by_name.setdefault(found.name, []).append((module, found))

    def module_of(self, wanted: Enum) -> tuple[str, ...]:
        return next(m for m, e in self.by_name[wanted.name] if e is wanted)

    def find(self, written: list[str], near: Enum) -> Enum | None:
        """The enum that type path `written` means inside `near`'s file."""
        candidates = self.by_name.get(written[-1], [])
        if len(candidates) <= 1:
            return candidates[0][1] if candidates else None
        qualifier = tuple(p for p in written[:-1] if p not in ("crate", "self", "super", "xlqy_core", "xlqy_app"))
        here = self.module_of(near)
        if qualifier:
            fits = [e for m, e in candidates if m[: len(qualifier)] == qualifier or m[-len(qualifier) :] == qualifier]
            if len(fits) != 1 and "super" in written:
                fits = [e for m, e in candidates if m[: len(here)] == here[:-1] + qualifier]
        else:
            fits = [e for m, e in candidates if e.path == near.path]
            if not fits:
                fits = [e for m, e in candidates if m[: len(here) - 1] == here[:-1]]
        if len(fits) != 1:
            places = ", ".join("::".join(m) for m, _ in candidates)
            raise SourceError(f"{near.path}: cannot tell which enum {'::'.join(written)} is ({places})")
        return fits[0]


def payload_path(variant: Variant) -> list[str] | None:
    """The type of a one-value tuple variant, without Box/Option/Vec."""
    if variant.shape != "tuple":
        return None
    parts = split_top(list(variant.payload), ",")
    if len(parts) != 1:
        return None
    tokens = parts[0]
    while len(tokens) > 3 and tokens[0].text in WRAPPERS and is_punct(tokens, 1, "<"):
        tokens = tokens[2:-1]
    names = [t.text for t in tokens if t.kind == "ident"]
    plain = all(t.kind == "ident" or t.text == "::" for t in tokens)
    return names if names and plain else None


def expand(index: EnumIndex, source: Enum, choices: set[str], used: set[str], prefix: str = "") -> dict[str, Name]:
    names = {}
    for variant in source.variants:
        path = prefix + variant.name
        name = Name(path, source.name, variant.line)
        written = payload_path(variant)
        inner = index.find(written, source) if written else None
        listed = {inner.name, path} & choices if inner is not None else set()
        if listed:
            used |= listed
            name.choices = frozenset(v.name for v in inner.variants)
        elif inner is not None and inner is not source and path.count("::") < 4:
            name.inner = expand(index, inner, choices, used, f"{path}::")
        names[variant.name] = name
    return names


def one_enum(root: Path, relative: str, name: str, index: EnumIndex) -> Enum:
    for _, found in index.by_name.get(name, []):
        if found.path == root / relative:
            return found
    raise SourceError(f"{relative} has no `enum {name}`: it moved, so update tools/client_features/code_facts.py")


def literals(tokens) -> frozenset[str]:
    return frozenset(t.text for t in tokens if t.kind == "str")


def only_watches(arm: Arm) -> bool:
    """`=> { ...; return true; }` in a `retain`: the command goes on to the dispatcher."""
    body = arm.body[1:-1] if arm.body and arm.body[0].text == "{" else arm.body
    return [t.text for t in body[-3:]] in (["return", "true", ";"], [";", "return", "true"]) or [
        t.text for t in body
    ] == ["return", "true"]


def sent_commands(body, shared_actions: dict[str, set[str]]) -> frozenset[str]:
    """ClientCommands a bridge arm sends without going through the reducer."""
    found = set()
    for after, name, _ in paths(body, "ClientCommand"):
        inner = next((v for at, v, _ in paths(body, "TeamCommand") if at > after), "")
        found.add(f"{name}::{inner}" if name == "Team" and inner else name)
    for _, name, _ in paths(body, "ServerAction"):
        found |= shared_actions.get(name, {name})
    found |= {HELPERS[t.text] for t in body if t.kind == "ident" and t.text in HELPERS}
    return frozenset(found - {"try_from"})


def action_commands(root: Path) -> dict[str, set[str]]:
    """`ServerAction::X` -> the ClientCommands `from_ui.rs` turns it into."""
    path = root / APP / "command/from_ui.rs"
    if not path.is_file():
        return {}
    tokens = read(path)
    found: dict[str, set[str]] = {}
    for span in match_blocks(tokens, ("action",)):
        i = span[0]
        for arm in arms(tokens, span):
            # The pattern is what stands between the previous arm and this body.
            names, commands = [], {name for _, name, _ in paths(arm.body, "ClientCommand")}
            while i < span[1] and not is_punct(tokens, i, "=>"):
                if is_ident(tokens, i, "ServerAction") and is_punct(tokens, i + 1, "::"):
                    names.append(tokens[i + 2].text)
                i += 1
            i += 1 + len(arm.body)
            for name in names:
                found.setdefault(name, set()).update(commands)
    return found


def bridge_verbs(root: Path) -> dict[str, Verb]:
    actions = action_commands(root)
    # The dispatcher's own folder comes first: its arms are the ones that count.
    folder = (root / DISPATCHER).parent
    files = sorted((root / BRIDGE).rglob("*.rs"), key=lambda path: (folder not in path.parents, path))
    if not (root / DISPATCHER).is_file():
        raise SourceError(f"{DISPATCHER} is gone: update tools/client_features/code_facts.py")
    verbs: dict[str, Verb] = {}
    for path in files:
        if is_test_file(path.relative_to(root / BRIDGE)) or ".verb" not in path.read_text(encoding="utf-8"):
            continue
        tokens = read(path)
        for span in match_blocks(tokens, (".", "verb", ".", "as_str", "(", ")")):
            for arm in arms(tokens, span):
                if only_watches(arm):
                    continue
                for name in arm.strings:
                    verb = Verb(
                        name,
                        str(path.relative_to(root)),
                        arm.line,
                        arm.body,
                        literals(arm.body),
                        sent_commands(arm.body, actions),
                    )
                    verbs.setdefault(name, verb)
    if not verbs:
        raise SourceError(f"no `match cmd.verb.as_str()` in {BRIDGE}: update tools/client_features/code_facts.py")
    if SETTINGS_VERB in verbs:
        settings = setting_groups(root / SETTINGS)
        verbs[SETTINGS_VERB].arguments |= settings
    return verbs


def setting_groups(path: Path) -> frozenset[str]:
    """First part of every `assistant_set` path: `["medicine", res, field] =>`."""
    tokens = read(path) if path.is_file() else []
    groups = set()
    for span in match_blocks(tokens, ("parts", ".", "as_slice", "(", ")")):
        groups |= {arm.strings[0] for arm in arms(tokens, span) if arm.strings}
    if not groups:
        raise SourceError(f"{SETTINGS}: cannot find the setting paths of {SETTINGS_VERB}")
    return frozenset(groups)


def page_keys(root: Path, scripts: godot_source.Scripts) -> None:
    """The keys the phone gets from Rust: `key(label, "verb", argument)`.
    `V3Page.gd` draws each of them as a button."""
    for path in sorted((root / PAGES).glob("*.rs")):
        if is_test_file(path.relative_to(root / BRIDGE)):
            continue
        tokens = read(path)
        for i, token in enumerate(tokens):
            if token.text != "key" or token.kind != "ident" or not is_punct(tokens, i + 1, "("):
                continue
            args = split_top(tokens[i + 2 : close_of(tokens, i + 1)], ",")
            if len(args) == 3 and len(args[1]) == 1 and args[1][0].kind == "str":
                call = godot_source.Call(path.name, token.line, frozenset(), False)
                scripts.calls.setdefault(args[1][0].text, []).append(call)


def collect(root: Path, choices: set[str]) -> Facts:
    index = EnumIndex([root / CORE, root / APP])
    used: set[str] = set()
    events = expand(index, one_enum(root, EVENT_FILE, "UiEvent", index), choices, used)
    session = expand(index, one_enum(root, SESSION_FILE, "SessionEvent", index), choices, used, "Session::")
    commands = expand(index, one_enum(root, COMMAND_FILE, "ClientCommand", index), set(), set())
    windows = {v.name: v.line for v in one_enum(root, WINDOW_FILE, "WindowId", index).variants}
    scripts = sorted((root / SCRIPTS).rglob("*.gd"))
    if not scripts:
        raise SourceError(f"{SCRIPTS} has no .gd files: update tools/client_features/code_facts.py")
    sent = godot_source.scan(scripts)
    page_keys(root, sent)
    return Facts(events, session, commands, windows, bridge_verbs(root), sent, used)
