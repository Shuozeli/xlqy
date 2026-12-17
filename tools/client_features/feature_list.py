"""The written list (`features/*.toml`), the rules it must follow, the accepted
differences (`accepted.toml`) and the generated document."""

from __future__ import annotations

import re
import tomllib
from dataclasses import dataclass
from pathlib import Path

from code_facts import SETTINGS_VERB, Facts, Name

HOME = "tools/client_features"
LIST = f"{HOME}/features"
INTERNAL = f"{HOME}/internal.toml"
ACCEPTED = f"{HOME}/accepted.toml"
DOCUMENT = "docs/client-features.md"
CHECK = f"uv run {HOME}/check.py"

STATUSES = ("same", "different", "missing", "phone_only", "not_needed")
NOTE_NEEDED = ("different", "missing", "not_needed")
BUDGET = ("missing", "different")
TEXT_FIELDS = ("id", "name", "desktop", "phone", "status", "note")
LIST_FIELDS = ("desktop_events", "desktop_commands", "phone_verbs", "phone_commands", "tests", "window")
ID = re.compile(r"[a-z0-9_]+(\.[a-z0-9_]+)+")
REQUIRED = ("id", "name", "status")
INTERNAL_TABLES = ("choices", "ui_events", "client_commands", "windows", "phone_verbs", "unused_phone_verbs")


@dataclass(frozen=True)
class Feature:
    area: str
    file: str
    id: str = ""
    name: str = ""
    desktop: str = ""
    phone: str = ""
    status: str = ""
    note: str = ""
    desktop_events: tuple[str, ...] = ()
    desktop_commands: tuple[str, ...] = ()
    phone_verbs: tuple[str, ...] = ()
    phone_commands: tuple[str, ...] = ()
    tests: tuple[str, ...] = ()
    window: tuple[str, ...] = ()


@dataclass
class Listing:
    features: list[Feature]
    titles: dict[str, str]  # area -> heading, in file order
    errors: list[str]


def load(root: Path) -> Listing:
    result = Listing([], {}, [])
    paths = sorted((root / LIST).glob("*.toml"))
    if not paths:
        result.errors.append(f"{LIST} has no .toml file: write the feature list first (see {HOME}/README.md).")
    for path in paths:
        file, area = f"{LIST}/{path.name}", path.stem
        try:
            data = tomllib.loads(path.read_text(encoding="utf-8"))
        except (tomllib.TOMLDecodeError, UnicodeDecodeError) as error:
            result.errors.append(f"{file} is not valid TOML ({error}): fix it.")
            continue
        title = data.pop("title", area)
        result.titles[area] = title if isinstance(title, str) else area
        if not isinstance(title, str):
            result.errors.append(f"{file}: title must be a text.")
        rows = data.pop("feature", [])
        for key in data:
            result.errors.append(f"{file}: {key!r} is not part of the format: use [[feature]] entries and `title`.")
        if not isinstance(rows, list) or not all(isinstance(row, dict) for row in rows):
            result.errors.append(f"{file}: write every entry as [[feature]].")
            continue
        for number, row in enumerate(rows, 1):
            result.features.append(_feature(area, file, number, row, result.errors))
    return result


def _feature(area: str, file: str, number: int, row: dict, errors: list[str]) -> Feature:
    where = f"{file}: {row['id'] if isinstance(row.get('id'), str) and row['id'] else f'entry {number}'}"
    values: dict = {}
    for key, value in row.items():
        if key in TEXT_FIELDS:
            if isinstance(value, str):
                values[key] = value.strip()
            else:
                errors.append(f"{where}: {key} must be a text.")
        elif key in LIST_FIELDS:
            if key == "window" and isinstance(value, str):
                value = [value]
            if isinstance(value, list) and all(isinstance(item, str) for item in value):
                values[key] = tuple(value)
            else:
                errors.append(f"{where}: {key} must be a list of texts.")
        else:
            errors.append(f"{where}: {key!r} is not a field of the format: remove it or fix its name.")
    for key in REQUIRED:
        if not values.get(key):
            errors.append(f"{where}: {key} is missing: fill it in.")
    return Feature(area, file, **values)


def load_internal(root: Path) -> tuple[dict[str, dict[str, str]], list[str]]:
    path = root / INTERNAL
    errors: list[str] = []
    data = tomllib.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}
    for table in data:
        if table not in INTERNAL_TABLES:
            errors.append(f"{INTERNAL}: [{table}] is not a known table: use one of {', '.join(INTERNAL_TABLES)}.")
    tables = {table: dict(data.get(table, {})) for table in INTERNAL_TABLES}
    for table, rows in tables.items():
        for name, reason in rows.items():
            if not isinstance(reason, str) or not reason.strip():
                errors.append(f"{INTERNAL}: {name} in [{table}] has no reason: write why no player does it.")
    return tables, errors


# --- names ------------------------------------------------------------------


def resolve(tree: dict[str, Name], written: str) -> tuple[Name | None, str]:
    """The node a written name means, and the choice after it ("Inventory")."""
    node, level = None, tree
    parts = written.split("::")
    for i, part in enumerate(parts):
        if part in level:
            node, level = level[part], level[part].inner
        elif node is not None and part in node.choices and i == len(parts) - 1:
            return node, part
        else:
            return None, ""
    return node, ""


def suggestion(tree: dict[str, Name], written: str) -> str:
    last = written.split("::")[-1]
    near = [leaf.path for top in tree.values() for leaf in top.leaves() if leaf.path.split("::")[-1] == last]
    return f" Did you mean {' or '.join(near[:3])}?" if near else ""


def command_heads(names) -> set[str]:
    return {name.split("::")[0] for name in names}


def same_commands(left: tuple[str, ...], right: tuple[str, ...]) -> bool:
    """Equal sets; "Team" equals "Team::Invite"."""

    def has(names, wanted: str) -> bool:
        return any(n == wanted or n.startswith(f"{wanted}::") or wanted.startswith(f"{n}::") for n in names)

    return all(has(right, n) for n in left) and all(has(left, n) for n in right)


# --- rules ------------------------------------------------------------------


def entry_errors(features: list[Feature], root: Path) -> list[str]:
    errors = []
    first: dict[str, str] = {}
    for f in features:
        where = f"{f.file}: {f.id or f.name or 'an entry'}"
        if f.id:
            if f.id in first:
                errors.append(f"{where}: this id is already used in {first[f.id]}: give one of them another id.")
            first.setdefault(f.id, f.file)
            if not ID.fullmatch(f.id):
                errors.append(f"{where}: an id is <area>.<name> in a-z, 0-9 and _: rename it.")
        if f.status and f.status not in STATUSES:
            errors.append(f"{where}: status {f.status!r} is not valid: use one of {', '.join(STATUSES)}.")
        if f.status in NOTE_NEEDED and not f.note:
            errors.append(f"{where}: status {f.status} needs a note: say what differs for the player.")
        if f.status in ("same", "different", "phone_only") and not f.phone:
            errors.append(f"{where}: status is {f.status} but phone is empty: say how to reach it on the phone.")
        if f.status == "missing" and f.phone:
            errors.append(f"{where}: status is missing but phone says how to reach it: use different, or empty phone.")
        if f.status == "missing" and f.phone_verbs:
            errors.append(f"{where}: status is missing but it names phone verbs: use different, or remove phone_verbs.")
        if f.status in STATUSES and f.status != "phone_only" and not f.desktop:
            errors.append(f"{where}: desktop is empty: say how to reach it on the desktop, or use phone_only.")
        if f.status == "phone_only" and (f.desktop or f.desktop_events):
            errors.append(f"{where}: status is phone_only but it names a desktop way: use same or different.")
        if f.status == "same" and not f.note and not same_commands(f.desktop_commands, f.phone_commands):
            desktop, phone = (", ".join(c) or "nothing" for c in (f.desktop_commands, f.phone_commands))
            errors.append(
                f"{where}: status is same but the desktop sends {desktop} and the phone sends {phone}: "
                "make the phone send the same, use different, or explain it in note."
            )
        for test in f.tests:
            if not (root / test).is_file():
                errors.append(f"{where}: the test {test} does not exist: fix the path or remove it.")
            elif not test.startswith("mobile/"):
                errors.append(f"{where}: {test} is not a phone test: name tests under mobile/ only.")
    return errors


def code_errors(features: list[Feature], facts: Facts, internal: dict[str, dict[str, str]]) -> tuple[list[str], list[str]]:
    """Errors and warnings from comparing the list with the source."""
    errors: list[str] = []
    warnings: list[str] = []
    seen: dict[str, set[str]] = {table: set() for table in INTERNAL_TABLES}
    events = {**facts.events, "Session": Name("Session", "SessionEvent", 0, facts.session)}

    for f in features:
        where = f"{f.file}: {f.id or f.name or 'an entry'}"
        for name in f.desktop_events:
            node, choice = resolve(events, name)
            if node is None:
                errors.append(
                    f"{where}: there is no UiEvent::{name} in the code: correct the name or remove it."
                    + suggestion(events, name)
                )
                continue
            seen["ui_events"].add(node.path)
            if choice in facts.windows and node.path in ("OpenWindow", "ToggleWindow"):
                seen["windows"].add(choice)
        for name in f.desktop_commands + f.phone_commands:
            node, _ = resolve(facts.commands, name)
            if node is None:
                errors.append(
                    f"{where}: there is no ClientCommand::{name} in the code: correct the name or remove it."
                    + suggestion(facts.commands, name)
                )
            else:
                seen["client_commands"].add(name.split("::")[0])
        for name in f.window:
            if name in facts.windows:
                seen["windows"].add(name)
            else:
                errors.append(f"{where}: there is no WindowId::{name} in the code: correct the name or remove it.")
        for written in f.phone_verbs:
            _check_verb(f, where, written, facts, seen["phone_verbs"], errors, warnings)

    # What a verb sends by itself must stand in an entry that names the verb.
    for verb in facts.verbs.values():
        naming = [f for f in features if any(v.partition(":")[0] == verb.name for v in f.phone_verbs)]
        written = command_heads(c for f in naming for c in f.phone_commands)
        unsaid = sorted(command_heads(verb.commands) - written)
        if naming and unsaid:
            errors.append(
                f"{naming[0].file}: {naming[0].id}: the phone verb {verb.name} sends {', '.join(unsaid)} but phone_commands "
                f"says {', '.join(sorted(written)) or 'nothing'}: correct it and compare it with the desktop."
            )

    for name, reason_names in (("ui_events", _leaf_names(facts)), ("client_commands", list(facts.commands)),
                               ("windows", list(facts.windows)), ("phone_verbs", list(facts.verbs)),
                               ("unused_phone_verbs", list(facts.verbs))):
        for exempt in internal[name]:
            if exempt not in reason_names:
                errors.append(f"{INTERNAL}: {exempt} in [{name}] is not in the code any more: remove the line.")
            elif exempt in seen["phone_verbs" if name == "unused_phone_verbs" else name]:
                errors.append(f"{INTERNAL}: {exempt} in [{name}] is named by a feature entry: remove the line here.")
    for choice in internal["choices"]:
        if choice not in facts.used_choices:
            errors.append(f"{INTERNAL}: {choice} in [choices] is not inside any UiEvent any more: remove the line.")

    for top in facts.events.values():
        for leaf in top.leaves():
            if leaf.path not in seen["ui_events"] and leaf.path not in internal["ui_events"]:
                errors.append(
                    f"UiEvent::{leaf.path} is in no entry: add it to {LIST}/<area>.toml "
                    "and say how the phone does it."
                )
    for name in facts.commands:
        if name not in seen["client_commands"] and name not in internal["client_commands"]:
            errors.append(
                f"ClientCommand::{name} is in no entry: add it to desktop_commands or phone_commands "
                f"of the feature that sends it, in {LIST}/<area>.toml."
            )
    for name in facts.windows:
        if name not in seen["windows"] and name not in internal["windows"]:
            errors.append(f"WindowId::{name} is in no entry: add window = \"{name}\" to the entry that opens it.")
    for verb in facts.verbs.values():
        called = verb.name in facts.scripts.calls
        if verb.name in internal["unused_phone_verbs"]:
            if called:
                errors.append(
                    f"{INTERNAL}: {verb.name} is in [unused_phone_verbs] but "
                    f"{facts.scripts.calls[verb.name][0].file} calls it: remove the line and name it in an entry."
                )
        elif verb.name not in seen["phone_verbs"] and verb.name not in internal["phone_verbs"]:
            place = f"The phone verb {verb.name} ({verb.file}:{verb.line})"
            if called:
                errors.append(
                    f"{place} is in no entry: add it to phone_verbs of its feature, "
                    f"or to [phone_verbs] in {INTERNAL} with a reason."
                )
            else:
                errors.append(
                    f"{place} is in no entry and no script calls it: give it a button and an entry, "
                    f"delete it, or list it in [unused_phone_verbs] in {INTERNAL} with a reason."
                )
    for verb, calls in sorted(facts.scripts.calls.items()):
        if verb not in facts.verbs:
            errors.append(
                f"{calls[0].file}:{calls[0].line} calls act(\"{verb}\"), which the phone bridge does not handle: "
                "add the arm or correct the verb."
            )
    warnings += [f"Doubtful phone call, please read it yourself: {line}." for line in facts.scripts.doubtful]
    return errors, warnings


def _leaf_names(facts: Facts) -> list[str]:
    return [leaf.path for top in facts.events.values() for leaf in top.leaves()]


def _check_verb(f: Feature, where: str, written: str, facts: Facts, seen: set[str],
                errors: list[str], warnings: list[str]) -> None:
    name, _, argument = written.partition(":")
    verb = facts.verbs.get(name)
    if verb is None:
        errors.append(f"{where}: the phone has no verb {name}: correct the name or remove it.")
        return
    seen.add(name)
    if argument and argument not in verb.arguments:
        errors.append(f"{where}: the phone verb {name} does not know {argument!r}: correct it or remove it.")
        return
    calls = facts.scripts.calls.get(name, [])
    if argument:
        if name == SETTINGS_VERB:
            sent = any(t == argument or t.startswith(f"{argument}.") for t in facts.scripts.literals)
        else:
            sent = any(argument in c.argument or not c.argument_known for c in calls)
        calls = calls if sent else []
    if not calls:
        if written in facts.scripts.doubtful_literals:
            warnings.append(f"{where}: {written} is only sent through a call this tool cannot read: check it yourself.")
        else:
            errors.append(
                f"{where}: no script in mobile/godot/scripts calls act(\"{written}\"), so a player cannot use it: "
                "add the button, or remove the verb and correct the status."
            )


# --- accepted differences ---------------------------------------------------


def open_gaps(features: list[Feature]) -> dict[str, list[str]]:
    return {status: sorted({f.id for f in features if f.status == status and f.id}) for status in BUDGET}


def accepted_errors(features: list[Feature], root: Path) -> list[str]:
    path = root / ACCEPTED
    gaps = open_gaps(features)
    if not path.is_file():
        count = sum(map(len, gaps.values()))
        return [f"{ACCEPTED} does not exist: review the {count} open differences, then run {CHECK} --accept."]
    data = tomllib.loads(path.read_text(encoding="utf-8"))
    errors = [f"{ACCEPTED}: {key!r} is not known: run {CHECK} --accept." for key in data if key not in BUDGET]
    status_of = {f.id: f.status for f in features}
    for status in BUDGET:
        accepted = set(data.get(status, []))
        for id_ in gaps[status]:
            if id_ not in accepted:
                errors.append(
                    f"{id_} is {status} on the phone and nobody accepted that: build it for the phone in this change. "
                    f"Only if the owner agrees to ship without it, run {CHECK} --accept."
                )
        for id_ in sorted(accepted - set(gaps[status])):
            now = f"now {status_of[id_]}" if id_ in status_of else "not in the list any more"
            errors.append(f"{ACCEPTED}: {id_} is {now}, not {status}: run {CHECK} --accept to take it off.")
    return errors


def render_accepted(features: list[Feature]) -> str:
    lines = [
        f"# Written by `{CHECK} --accept`; do not edit by hand.",
        "# Differences between the two clients that are known and accepted for now.",
        "# This file may only get shorter: a new id here needs the owner's consent.",
    ]
    for status, ids in open_gaps(features).items():
        lines += ["", f"{status} = ["] + [f'  "{id_}",' for id_ in ids] + ["]"]
    return "\n".join(lines) + "\n"


# --- document ---------------------------------------------------------------

STATUS_TEXT = {
    "same": "一致",
    "different": "有差别",
    "missing": "手机没有",
    "phone_only": "仅手机有",
    "not_needed": "手机不需要",
}


def _cell(text: str) -> str:
    return " ".join(text.split()).replace("|", "\\|") or "—"


def _row(*cells) -> str:
    return "| " + " | ".join(str(c) for c in cells) + " |"


def _table(*heads: str) -> list[str]:
    return [_row(*heads), _row(*["---"] * len(heads))]


def render_document(listing: Listing) -> str:
    features = listing.features
    areas = [a for a in listing.titles if any(f.area == a for f in features)]
    lines = [
        "# 电脑版与手机版功能对照",
        "",
        f"<!-- 自动生成，请勿手改。来源：{LIST}/*.toml；更新命令：{CHECK} --write-doc -->",
        "",
        "> 本页自动生成，请勿手改。要改内容，请改 "
        f"`{LIST}/` 里的条目，再运行 `{CHECK} --write-doc`。",
        "",
        "## 总览",
        "",
        *_table("区域", "共", "一致", "有差别", "手机没有", "仅手机有", "手机不需要", "一致且有手机测试"),
    ]

    def counts(rows: list[Feature]) -> list[int]:
        by = {s: sum(f.status == s for f in rows) for s in STATUSES}
        tested = sum(f.status == "same" and bool(f.tests) for f in rows)
        return [len(rows), by["same"], by["different"], by["missing"], by["phone_only"], by["not_needed"], tested]

    for area in areas:
        lines.append(_row(_cell(listing.titles[area]), *counts([f for f in features if f.area == area])))
    lines.append(_row("**合计**", *(f"**{n}**" for n in counts(features))))

    lines += ["", "## 差异", ""]
    for status, heading in (("missing", "手机没有的功能"), ("different", "手机有、但不一样的功能")):
        rows = [f for a in areas for f in features if f.area == a and f.status == status]
        lines += [f"### {heading}（{len(rows)}）", ""]
        if not rows:
            lines += ["没有。", ""]
            continue
        if status == "missing":
            lines += _table("区域", "功能", "电脑版怎么做", "说明")
            lines += [_row(*map(_cell, (listing.titles[f.area], f.name, f.desktop, f.note))) for f in rows]
        else:
            lines += _table("区域", "功能", "电脑版怎么做", "手机版怎么做", "差别")
            lines += [_row(*map(_cell, (listing.titles[f.area], f.name, f.desktop, f.phone, f.note))) for f in rows]
        lines.append("")

    lines += ["## 完整列表", ""]
    for area in areas:
        lines += [f"### {_cell(listing.titles[area])}", ""]
        lines += _table("功能", "电脑版怎么做", "手机版怎么做", "状态", "手机测试")
        for f in features:
            if f.area == area:
                lines.append(_row(
                    *map(_cell, (f.name, f.desktop, f.phone)),
                    STATUS_TEXT.get(f.status, _cell(f.status)), "有" if f.tests else "无",
                ))
        lines.append("")
    return "\n".join(lines).rstrip("\n") + "\n"


def document_errors(listing: Listing, root: Path) -> list[str]:
    path = root / DOCUMENT
    if path.is_file() and path.read_text(encoding="utf-8") == render_document(listing):
        return []
    state = "is out of date" if path.is_file() else "does not exist"
    return [f"{DOCUMENT} {state}: run {CHECK} --write-doc and commit the result."]
