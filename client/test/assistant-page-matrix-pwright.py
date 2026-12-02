"""Audit all eight source Assistant pages in real Chrome through Pwright."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
from itertools import pairwise
from pathlib import Path
from urllib.parse import urlencode

from assistant_source_form import validate_footer_geometry
from gameplay_browser import GameBrowser, static_asset_base
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

PAGES: tuple[tuple[str, tuple[str, ...], frozenset[str]], ...] = (
    (
        "基本设置",
        (
            "assistant.activity.0.toggle",
            "assistant.activity.1.toggle",
            "assistant.activity.2.toggle",
            "assistant.activity.3.toggle",
            "assistant.activity.4.toggle",
            "assistant.medicine.master",
            "assistant.meditation.master",
            "assistant.escape.master",
            "assistant.chat.master",
            "assistant.auto-team.master",
            "assistant.auto-mount.master",
            "assistant.auto-open-package.master",
            "assistant.auto-repair.master",
            "assistant.auto-identify.master",
            "assistant.show-life",
            "assistant.learning.discipline",
            "assistant.settings.reload",
            "assistant.settings.save",
            "assistant.exchange.kind",
            "assistant.exchange.start",
            "assistant.exchange.stop",
        ),
        frozenset(),
    ),
    (
        "技能助手",
        tuple(
            f"assistant.skill.attack.{index}.{control}"
            for index in range(6)
            for control in ("toggle", "select", "interval")
        )
        + tuple(
            f"assistant.skill.buff.{index}.{control}"
            for index in range(4)
            for control in ("toggle", "select", "interval")
        ),
        frozenset(),
    ),
    (
        "物品助手",
        (
            "assistant.items.container",
            "assistant.items.shop",
            "assistant.items.open-ranking",
            "assistant.items.open-shop",
            "assistant.items.open-store",
            "assistant.items.use",
            "assistant.items.sell",
        ),
        frozenset({"assistant.items.use", "assistant.items.sell"}),
    ),
    (
        "保护助手",
        tuple(
            f"assistant.medicine.{resource}.{control}"
            for resource in ("life", "thew", "mana", "pet-life")
            for control in ("enabled", "threshold", "item", "interval")
        )
        + tuple(
            f"assistant.meditation.{resource}.{control}"
            for resource in ("life", "thew", "mana", "pet-life")
            for control in ("enabled", "threshold")
        )
        + tuple(
            f"assistant.escape.{grade}.enabled"
            for grade in ("green", "blue", "purple", "gold")
        )
        + ("assistant.efficiency.enabled", "assistant.efficiency.interval"),
        frozenset(),
    ),
    (
        "聊天助手",
        (
            "assistant.chat.channel",
            "assistant.chat.interval",
            "assistant.chat.lines",
        ),
        frozenset(),
    ),
    (
        "任务助手",
        (
            "assistant.tasks.refresh",
            "assistant.tasks.navigate",
        ),
        frozenset({"assistant.tasks.navigate"}),
    ),
    (
        "过滤助手",
        tuple(
            f"assistant.filters.{kind}.{control}"
            for kind in (0, 4, 2, 3)
            for control in ("group", "enabled", "memo", "lines")
        ),
        frozenset(),
    ),
    (
        "助手统计",
        (
            "assistant.statistics.memo",
            "assistant.statistics.autosave",
            "assistant.statistics.refresh",
            "assistant.statistics.clear",
        ),
        frozenset({"assistant.statistics.autosave"}),
    ),
)

FIXED_SELECTOR_CHOICES = {
    "assistant.learning.discipline": "assistant.learning.discipline.choice.0",
    "assistant.exchange.kind": "assistant.exchange.kind.choice.0",
    **{
        f"assistant.skill.attack.{index}.select": f"assistant.skill.attack.{index}.choice.0"
        for index in range(6)
    },
    **{
        f"assistant.skill.buff.{index}.select": f"assistant.skill.buff.{index}.choice.0"
        for index in range(4)
    },
    "assistant.items.container": "assistant.items.container.0",
    "assistant.items.shop": "assistant.items.shop.0",
    "assistant.chat.channel": "assistant.chat.channel.0",
}

EDITABLE_SELECTOR_WIDTHS = {
    **{
        f"assistant.skill.{group}.{index}.interval": 89
        for group, count in (("attack", 6), ("buff", 4))
        for index in range(count)
    },
    **{
        f"assistant.medicine.{resource}.{field}": width
        for resource in ("life", "thew", "mana", "pet-life")
        for field, width in (("threshold", 49), ("item", 73), ("interval", 41))
    },
    **{
        f"assistant.meditation.{resource}.threshold": 49
        for resource in ("life", "thew", "mana", "pet-life")
    },
    "assistant.efficiency.interval": 49,
    "assistant.chat.interval": 81,
}

# Item-name suggestions depend on live inventory contents. Geometry covers
# those four controls, while the deterministic edge behavior gate uses only
# numeric selectors whose source choices always exist.
EDITABLE_SELECTOR_CHOICES = {
    identifier: f"{identifier}.choice.0"
    for identifier in EDITABLE_SELECTOR_WIDTHS
    if not identifier.endswith(".item")
}

EDITABLE_SELECTOR_CATALOGUES = {
    **{
        f"assistant.skill.attack.{index}.interval": [str(value) for value in range(1, 11)]
        for index in range(6)
    },
    **{
        f"assistant.skill.buff.{index}.interval": [
            str(value) for value in range(100, 601, 100)
        ]
        # Assistant.dfm ComboBox81..84 (all four support rows) list 100..600.
        for index in range(4)
    },
    **{
        f"assistant.medicine.{resource}.threshold": [
            str(value) for value in range(10, 91, 10)
        ]
        for resource in ("life", "thew", "mana", "pet-life")
    },
    **{
        f"assistant.medicine.{resource}.interval": [
            str(value) for value in range(2, 11)
        ]
        for resource in ("life", "thew", "mana", "pet-life")
    },
    **{
        f"assistant.meditation.{resource}.threshold": [
            str(value) for value in range(10, 91, 10)
        ]
        for resource in ("life", "thew", "mana", "pet-life")
    },
    "assistant.efficiency.interval": [
        str(value) for value in (10, 20, 30, 60, 90, 120, 180, 300)
    ],
    "assistant.chat.interval": [
        str(value) for value in (10, 20, 30, 40, 50, 60, 100, 200, 300, 500)
    ],
}


def build_auto_login_url(
    base_url: str,
    backend_url: str,
    ws_url: str,
    account: str,
    password: str,
    character: str,
) -> str:
    """Build the same typed production URL used by the complete Assistant E2E."""
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            "asset-base": static_asset_base(backend_url),
            "account": account,
            "password": password,
            "char": character,
            "debug-simulation": "1",
            "ws-url": ws_url,
            "server-http-base": backend_url.rstrip("/"),
        }
    )


def validate_controls(
    nodes: list[dict], required: tuple[str, ...], allowed_disabled: frozenset[str]
) -> list[dict]:
    """Return stable rows only after every source control passes its gate."""
    rows: list[dict] = []
    for identifier in required:
        matches = [node for node in nodes if node.get("id") == identifier]
        if len(matches) != 1:
            raise AssertionError(
                f"{identifier}: expected exactly one trace node, got {len(matches)}"
            )
        node = matches[0]
        if node.get("visible") is not True or not node.get("rect"):
            raise AssertionError(
                f"{identifier}: source control is not visibly targetable"
            )
        interaction = node.get("interaction")
        if interaction == "disabled" and identifier not in allowed_disabled:
            raise AssertionError(
                f"{identifier}: source control is unexpectedly disabled"
            )
        rows.append(
            {
                "id": identifier,
                "rect": node["rect"],
                "interaction": interaction,
                "text": [
                    paint.get("value")
                    for paint in node.get("paint", [])
                    if paint.get("kind") == "text"
                ],
            }
        )
    return rows


def validate_skill_checkbox_geometry(controls: list[dict]) -> dict[str, object]:
    """Reject wrapped skill labels whose hit regions diverge from the DFM."""
    toggles = [row for row in controls if row["id"].endswith(".toggle")]
    if len(toggles) != 10:
        raise AssertionError(
            f"expected ten source skill checkboxes, got {len(toggles)}"
        )
    for row in toggles:
        rect = row["rect"]
        if abs(rect["width"] - 8_100) > 5 or abs(rect["height"] - 1_700) > 5:
            raise AssertionError(
                f"{row['id']}: expected Assistant.dfm 81x17 hit region, got "
                f"{rect['width'] / 100:.2f}x{rect['height'] / 100:.2f}"
            )
    for group in ("attack", "buff"):
        rows = sorted(
            (row for row in toggles if f".{group}." in row["id"]),
            key=lambda row: int(row["id"].split(".")[3]),
        )
        for previous, current in pairwise(rows):
            previous_rect = previous["rect"]
            current_rect = current["rect"]
            if current_rect["y"] < previous_rect["y"] + previous_rect["height"]:
                raise AssertionError(
                    f"source skill hit regions overlap: {previous['id']} and {current['id']}"
                )
    return {
        "checkbox_count": len(toggles),
        "dfm_size": {"width": 81, "height": 17},
        "non_overlapping": True,
    }


def validate_fixed_checkbox_heights(controls: list[dict]) -> dict[str, object]:
    """Reject fixed Delphi checkboxes that wrap beyond their 17 px source row."""
    fixed_ids = {
        "assistant.medicine.master",
        "assistant.meditation.master",
        "assistant.escape.master",
        "assistant.chat.master",
        "assistant.auto-team.master",
        "assistant.auto-mount.master",
        "assistant.auto-open-package.master",
        "assistant.auto-repair.master",
        "assistant.auto-identify.master",
        "assistant.show-life",
        "assistant.efficiency.enabled",
        "assistant.statistics.autosave",
    }
    fixed = [
        row
        for row in controls
        if row["id"] in fixed_ids
        or row["id"].startswith("assistant.activity.")
        or row["id"].endswith(".enabled")
        or row["id"].endswith(".toggle")
    ]
    source_widths = {
        **{f"assistant.activity.{index}.toggle": 81 for index in range(5)},
        "assistant.medicine.master": 81,
        "assistant.meditation.master": 73,
        "assistant.escape.master": 73,
        "assistant.chat.master": 73,
        "assistant.auto-team.master": 73,
        "assistant.auto-mount.master": 73,
        "assistant.auto-open-package.master": 73,
        "assistant.auto-repair.master": 81,
        "assistant.auto-identify.master": 73,
        "assistant.show-life": 73,
        "assistant.escape.green.enabled": 92,
        "assistant.escape.blue.enabled": 97,
        "assistant.escape.purple.enabled": 97,
        "assistant.escape.gold.enabled": 97,
        "assistant.efficiency.enabled": 65,
        "assistant.filters.0.enabled": 169,
        "assistant.filters.4.enabled": 161,
        "assistant.filters.2.enabled": 161,
        "assistant.filters.3.enabled": 161,
        "assistant.statistics.autosave": 137,
    }
    for row in fixed:
        height = row["rect"]["height"]
        if abs(height - 1_700) > 5:
            raise AssertionError(
                f"{row['id']}: expected fixed 17 px source hit height, got "
                f"{height / 100:.2f} px"
            )
        expected_width = source_widths.get(row["id"])
        if expected_width is not None:
            width = row["rect"]["width"]
            if abs(width - expected_width * 100) > 5:
                raise AssertionError(
                    f"{row['id']}: expected fixed {expected_width} px source hit width, "
                    f"got {width / 100:.2f} px"
                )
    return {
        "checkbox_count": len(fixed),
        "source_height": 17,
        "source_width_count": sum(row["id"] in source_widths for row in fixed),
    }


def validate_fixed_selector_geometry(controls: list[dict]) -> dict[str, object]:
    """Reject non-editable selectors whose pointer region drifts from the DFM."""
    expected = {
        "assistant.learning.discipline": 153,
        "assistant.exchange.kind": 153,
        **{f"assistant.skill.attack.{index}.select": 90 for index in range(6)},
        **{f"assistant.skill.buff.{index}.select": 89 for index in range(4)},
        "assistant.items.container": 113,
        "assistant.items.shop": 113,
        "assistant.chat.channel": 81,
    }
    rows = [row for row in controls if row["id"] in expected]
    for row in rows:
        rect = row["rect"]
        width = expected[row["id"]]
        if abs(rect["width"] - width * 100) > 5 or abs(rect["height"] - 2_000) > 5:
            raise AssertionError(
                f"{row['id']}: expected fixed {width}x20 source selector, got "
                f"{rect['width'] / 100:.2f}x{rect['height'] / 100:.2f}"
            )
    return {"selector_count": len(rows), "source_height": 20}


def validate_editable_selector_geometry(nodes: list[dict]) -> dict[str, object]:
    """Require every editable combo editor and arrow to fill its DFM rect."""
    # egui's text line metrics can quantize the editor by 0.25 px in a browser
    # frame. The arrow is a source-authored rect and remains exact; a 0.5 px
    # editor tolerance still rejects the old intrinsic ~18.23 px response.
    editor_tolerance = 50
    rows = []
    for identifier, width in EDITABLE_SELECTOR_WIDTHS.items():
        editor = next((node for node in nodes if node.get("id") == identifier), None)
        arrow = next(
            (node for node in nodes if node.get("id") == identifier + ".choices"),
            None,
        )
        if editor is None and arrow is None:
            continue
        if not editor or not arrow or not editor.get("rect") or not arrow.get("rect"):
            raise AssertionError(
                f"{identifier}: editable selector is missing its editor or arrow trace"
            )
        editor_rect = editor["rect"]
        arrow_rect = arrow["rect"]
        if (
            abs(editor_rect["height"] - 2_000) > editor_tolerance
            or abs(arrow_rect["height"] - 2_000) > 5
            or abs(arrow_rect["width"] - 1_600) > 5
            or abs(editor_rect["y"] - arrow_rect["y"]) > editor_tolerance
            or abs(editor_rect["x"] + editor_rect["width"] - arrow_rect["x"])
            > editor_tolerance
            or abs(editor_rect["width"] + arrow_rect["width"] - width * 100)
            > editor_tolerance
        ):
            raise AssertionError(
                f"{identifier}: expected adjacent editor+arrow {width}x20 with "
                f"16x20 arrow, got editor={editor_rect!r} arrow={arrow_rect!r}"
            )
        rows.append(identifier)
    return {
        "selector_count": len(rows),
        "source_height": 20,
        "arrow_width": 16,
    }


def validate_composite_checkbox_geometry(nodes: list[dict]) -> dict[str, object]:
    """Require the full DFM checkbox behind each overlaid protection editor."""
    expected = {
        **{
            f"assistant.medicine.{key}.enabled.source": 377
            for key in ("life", "thew", "mana", "pet-life")
        },
        **{
            f"assistant.meditation.{key}.enabled.source": 201
            for key in ("life", "thew", "mana", "pet-life")
        },
    }
    rows = []
    for identifier, width in expected.items():
        matches = [node for node in nodes if node.get("id") == identifier]
        if len(matches) != 1:
            raise AssertionError(
                f"{identifier}: expected one full source checkbox, got {len(matches)}"
            )
        node = matches[0]
        rect = node.get("rect") or {}
        if node.get("visible") is not True:
            raise AssertionError(f"{identifier}: full source checkbox is hidden")
        if (
            abs(rect.get("width", 0) - width * 100) > 5
            or abs(rect.get("height", 0) - 1_700) > 5
        ):
            raise AssertionError(
                f"{identifier}: expected {width}x17 DFM checkbox, got "
                f"{rect.get('width', 0) / 100:.2f}x{rect.get('height', 0) / 100:.2f}"
            )
        rows.append(identifier)
    return {"checkbox_count": len(rows), "medicine_width": 377, "meditation_width": 201}


def composite_checkbox_text(browser: GameBrowser, identifier: str) -> str:
    """Read the visible on/off text from the small semantic checkbox target."""
    return browser.ev(
        "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier)
        + ");const values=(n?.paint||[]).filter(p=>p.kind==='text').map(p=>p.value);"
        + "if(values.length!==1||!['开','关'].includes(values[0]))throw Error('bad checkbox trace');"
        + "return values[0];})()"
    )


def click_composite_caption(browser: GameBrowser, identifier: str) -> dict[str, object]:
    """Click the exposed DFM caption, outside both safe target and editors."""
    source_id = identifier + ".source"
    x, y = browser.ev(
        "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
        + json.dumps(source_id)
        + ");if(!n?.rect)throw Error('missing composite checkbox');"
        + "const r=n.rect,c=document.querySelector('#game').getBoundingClientRect(),"
        + "s=Math.min(c.width/800,c.height/600);"
        + "return [Math.round(c.left+(c.width-800*s)/2+(r.x+15600)/100*s),"
        + "Math.round(c.top+(c.height-600*s)/2+(r.y+r.height/2)/100*s)];})()"
    )
    before = composite_checkbox_text(browser, identifier)
    expected = "关" if before == "开" else "开"
    browser.pw("hover-at", str(x), str(y))
    browser.ev(
        "new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))"
    )
    browser.pw("click-at", str(x), str(y), "--button", "left")
    browser.wait(
        "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier)
        + ");return (n?.paint||[]).some(p=>p.kind==='text'&&p.value==="
        + json.dumps(expected, ensure_ascii=False)
        + ");})()"
    )
    browser.pw("click-at", str(x), str(y), "--button", "left")
    browser.wait(
        "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier)
        + ");return (n?.paint||[]).some(p=>p.kind==='text'&&p.value==="
        + json.dumps(before, ensure_ascii=False)
        + ");})()"
    )
    return {
        "id": identifier,
        "source_id": source_id,
        "caption_offset_x": 156,
        "viewport_point": [x, y],
        "before": before,
        "toggled": expected,
        "restored": composite_checkbox_text(browser, identifier),
    }


def open_fixed_selector_at_top_edge(
    browser: GameBrowser, identifier: str
) -> dict[str, object]:
    """Prove the full 20 px source selector accepts pointer input at its edge."""
    choice = FIXED_SELECTOR_CHOICES[identifier]
    x, y = browser.ev(
        "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
        + json.dumps(identifier)
        + ");if(!n?.rect)throw Error('missing fixed selector');"
        + "const r=n.rect,c=document.querySelector('#game').getBoundingClientRect(),"
        + "s=Math.min(c.width/800,c.height/600);"
        + "return [c.left+(c.width-800*s)/2+(r.x+r.width/2)/100*s,"
        + "c.top+(c.height-600*s)/2+(r.y+25)/100*s];})()"
    )
    browser.pw("hover-at", str(x), str(y))
    browser.ev(
        "new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))"
    )
    browser.pw("click-at", str(x), str(y), "--button", "left")
    visible = (
        "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==="
        + json.dumps(choice)
        + "&&n.visible)"
    )
    browser.wait(visible)
    # A global Escape also closes the Assistant window in the game. Toggle the
    # source owner itself so this gate closes only the popup it opened.
    browser.pw("click-at", str(x), str(y), "--button", "left")
    browser.wait("!(" + visible + ")")
    return {
        "id": identifier,
        "choice": choice,
        "source_edge_offset_y": 0.25,
        "viewport_point": [x, y],
        "opened": True,
        "closed": True,
    }


def open_editable_selector_at_bottom_edge(
    browser: GameBrowser, identifier: str
) -> dict[str, object]:
    """Prove the editable arrow accepts input at the DFM control's bottom edge."""
    choice = EDITABLE_SELECTOR_CHOICES[identifier]
    arrow = identifier + ".choices"
    x, y = browser.ev(
        "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
        + json.dumps(arrow)
        + ");if(!n?.rect)throw Error('missing editable selector arrow');"
        + "const r=n.rect,c=document.querySelector('#game').getBoundingClientRect(),"
        + "s=Math.min(c.width/800,c.height/600);"
        + "return [c.left+(c.width-800*s)/2+(r.x+r.width/2)/100*s,"
        + "c.top+(c.height-600*s)/2+(r.y+r.height-25)/100*s];})()"
    )
    browser.pw("hover-at", str(x), str(y))
    browser.ev(
        "new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))"
    )
    browser.pw("click-at", str(x), str(y), "--button", "left")
    visible = (
        "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==="
        + json.dumps(choice)
        + "&&n.visible)"
    )
    browser.wait(visible)
    catalogue = browser.ev(
        "(()=>{const prefix="
        + json.dumps(identifier + ".choice.")
        + ",nodes=JSON.parse(window.xlqy_render()).ui_trace.nodes;return nodes"
        + ".filter(n=>n.visible&&n.id.startsWith(prefix))"
        + ".map(n=>({index:Number(n.id.slice(prefix.length)),value:(n.paint||[])"
        + ".find(p=>p.kind==='text')?.value??null}))"
        + ".sort((a,b)=>a.index-b.index).map(row=>row.value);})()"
    )
    expected_catalogue = EDITABLE_SELECTOR_CATALOGUES[identifier]
    if catalogue != expected_catalogue:
        raise AssertionError(
            f"{identifier}: expected source choices {expected_catalogue!r}, "
            f"got {catalogue!r}"
        )
    browser.click(identifier)
    browser.wait("!(" + visible + ")")
    return {
        "id": identifier,
        "choice": choice,
        "source_edge_offset_y": 19.75,
        "viewport_point": [x, y],
        "opened": True,
        "closed": True,
        "catalogue": catalogue,
    }


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def source_character_name(account: str) -> str:
    """Return a stable CP936-valid name that does not use an English word prefix."""
    suffix = "".join(character for character in account if character.isalnum())[-4:]
    assert len(suffix) == 4, "browser account needs a four-character name suffix"
    return "矩阵" + suffix


def create_character(browser: GameBrowser, account: str) -> None:
    browser.websocket_preflight()
    browser.forget_remembered_login()
    browser.click("session.login.clear")
    for field, value in (("account", account), ("password", "play")):
        browser.click("session.login." + field)
        for character in value:
            browser.pw("press", character)
    browser.click("session.login.register")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.create")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterCreate'")
    browser.click("session.character-create.choice.taoist-female")
    browser.click("session.character-create.name")
    for character in source_character_name(account):
        browser.pw("press", character)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url")
    parser.add_argument("--base-url")
    parser.add_argument("--backend-url")
    parser.add_argument("--ws-url")
    parser.add_argument("--auto-account")
    parser.add_argument("--auto-password")
    parser.add_argument("--auto-character")
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--account")
    parser.add_argument("--create-character", action="store_true")
    options = parser.parse_args()
    auto_values = (
        options.base_url,
        options.backend_url,
        options.ws_url,
        options.auto_account,
        options.auto_password,
        options.auto_character,
    )
    if options.url and any(value is not None for value in auto_values):
        parser.error("--url cannot be combined with auto-login URL fields")
    if not options.url:
        if any(value is None for value in auto_values):
            parser.error(
                "provide --url or all of --base-url, --backend-url, --ws-url, "
                "--auto-account, --auto-password and --auto-character"
            )
        options.url = build_auto_login_url(*auto_values)
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), (
        "task-specific Pwright directory already exists"
    )
    assert not options.out.exists(), "preserve prior browser evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    report: dict[str, object] = {
        "status": "running",
        "scenario": "source-assistant-eight-page-browser-matrix",
        "url": options.url,
        "chrome": chrome,
        "pages": [],
    }
    opened = False
    try:
        # Arrange: the caller supplies an isolated authenticated character URL.
        browser.pw("open", options.url)
        opened = True
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        if options.create_character:
            assert options.account, "--create-character requires --account"
            create_character(browser, options.account)
        elif options.account:
            browser.login(options.account)
        browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
        browser.ready()
        websocket = browser.websocket_preflight()
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return "
            "r.assistant_status_ui?.synchronized===true&&"
            "r.assistant_config_ui?.initialized===true;})()"
        )
        baseline = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "player:r.player.name,map:r.map_name,actor_count:r.actor_count,"
            "actor_sprites:r.actor_sprites,config_version:r.assistant_config_ui.config_version,"
            "config_revision:r.assistant_config_ui.server_revision};})()"
        )
        browser.click("hud.assistant-toggle")
        browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')")
        footer_geometry = validate_footer_geometry(
            browser.ev("JSON.parse(window.xlqy_render()).ui_trace.nodes")
        )
        report["footer_geometry"] = footer_geometry

        # Act / Assert: each click is a real canvas pointer event. The typed
        # render trace is only the assertion surface; it never changes state.
        for page, required, allowed_disabled in PAGES:
            browser.click(f"assistant.tab.{page}")
            browser.wait(
                "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab==="
                + json.dumps(page, ensure_ascii=False)
            )
            browser.wait(
                "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes;return "
                + "&&".join(
                    f"n.some(x=>x.id==={json.dumps(identifier)}&&x.visible)"
                    for identifier in required
                )
                + ";})()"
            )
            nodes = browser.ev("JSON.parse(window.xlqy_render()).ui_trace.nodes")
            controls = validate_controls(nodes, required, allowed_disabled)
            source_geometry = {
                "fixed_checkboxes": validate_fixed_checkbox_heights(controls),
                "fixed_selectors": validate_fixed_selector_geometry(controls),
                "editable_selectors": validate_editable_selector_geometry(nodes),
                "skill_checkboxes": (
                    validate_skill_checkbox_geometry(controls)
                    if page == "技能助手"
                    else None
                ),
                "composite_checkboxes": (
                    validate_composite_checkbox_geometry(nodes)
                    if page == "保护助手"
                    else None
                ),
            }
            composite_behavior = None
            if page == "保护助手":
                composite_behavior = [
                    click_composite_caption(browser, f"assistant.{group}.{key}.enabled")
                    for group in ("medicine", "meditation")
                    for key in ("life", "thew", "mana", "pet-life")
                ]
            fixed_selector_behavior = [
                open_fixed_selector_at_top_edge(browser, row["id"])
                for row in controls
                if row["id"] in FIXED_SELECTOR_CHOICES
            ]
            editable_selector_behavior = [
                open_editable_selector_at_bottom_edge(browser, row["id"])
                for row in controls
                if row["id"] in EDITABLE_SELECTOR_CHOICES
            ]
            if page == "任务助手":
                npc_rows = [
                    node
                    for node in nodes
                    if node.get("visible")
                    and node.get("id", "").startswith("assistant.tasks.npc.")
                ]
                task_rows = [
                    node
                    for node in nodes
                    if node.get("visible")
                    and node.get("id", "").startswith("assistant.tasks.row.")
                ]
                if not npc_rows or not task_rows:
                    raise AssertionError(
                        f"task page lacks live NPC/task rows: npc={len(npc_rows)} task={len(task_rows)}"
                    )
            screenshot = options.out / f"{len(report['pages']) + 1:02d}-{page}.png"
            browser.pw("screenshot", "--filename", str(screenshot))
            report["pages"].append(
                {
                    "title": page,
                    "controls": controls,
                    "source_geometry": source_geometry,
                    "composite_checkbox_behavior": composite_behavior,
                    "fixed_selector_behavior": fixed_selector_behavior,
                    "editable_selector_behavior": editable_selector_behavior,
                    "visible_assistant_nodes": len(
                        [
                            node
                            for node in nodes
                            if node.get("visible")
                            and node.get("id", "").startswith("assistant.")
                        ]
                    ),
                    "screenshot": screenshot.name,
                    "screenshot_sha256": sha256(screenshot),
                }
            )
        report.update(
            status="passed",
            baseline=baseline,
            websocket=websocket,
        )
    except Exception as error:
        failure_context: dict[str, object] = {}
        for key, expression in (
            ("session", "JSON.parse(window.xlqy_session_state())"),
            ("ui", "JSON.parse(window.xlqy_ui_state())"),
        ):
            try:
                failure_context[key] = browser.ev(expression)
            except RuntimeError as diagnostic_error:
                failure_context[key] = {"diagnostic_error": repr(diagnostic_error)}
        report.update(
            status="failed",
            error=repr(error),
            failure_context=failure_context,
        )
        raise
    finally:
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        if opened:
            browser.pw("close")


if __name__ == "__main__":
    main()
