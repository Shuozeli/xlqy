"""AAA contracts for bounded Pwright subprocess execution."""

from __future__ import annotations

import json
import shutil
import subprocess

import pytest
from gameplay_browser.driver import (
    PAINT_SETTLE_JS,
    GameBrowser,
    close_mac_about_pages,
    pwright_command_timeout,
)


def test_default_command_timeout_is_bounded() -> None:
    # Arrange / Act
    timeout = pwright_command_timeout(("eval", "true"))

    # Assert
    assert timeout == 60.0


def test_explicit_wait_timeout_receives_a_process_grace_period() -> None:
    # Arrange / Act
    timeout = pwright_command_timeout(("wait-until", "true", "--timeout", "120000"))

    # Assert
    assert timeout == 135.0


def test_hung_pwright_command_fails_with_a_bounded_diagnostic(
    monkeypatch: pytest.MonkeyPatch, tmp_path
) -> None:
    # Arrange
    observed: dict[str, object] = {}

    def hang(command, **kwargs):
        observed.update(kwargs)
        raise subprocess.TimeoutExpired(
            command,
            kwargs["timeout"],
            output="partial-out",
            stderr="partial-error",
        )

    monkeypatch.setattr(subprocess, "run", hang)
    browser = GameBrowser(tmp_path)

    # Act / Assert
    with pytest.raises(RuntimeError, match="timed out after 60s") as error:
        browser.pw("eval", "true")
    assert observed["timeout"] == 60.0
    assert "partial-out" in str(error.value)
    assert "partial-error" in str(error.value)


def test_explicit_loopback_cdp_endpoint_is_used_by_pwright(
    monkeypatch: pytest.MonkeyPatch, tmp_path
) -> None:
    # Arrange
    observed: dict[str, object] = {}

    def succeed(command, **kwargs):
        observed["command"] = command
        return subprocess.CompletedProcess(command, 0, stdout="true\n", stderr="")

    monkeypatch.setattr(subprocess, "run", succeed)
    browser = GameBrowser(tmp_path, "http://127.0.0.1:19303/")

    # Act
    result = browser.pw("eval", "true")

    # Assert
    assert result == "true"
    assert observed["command"] == [
        "pwright",
        "--cdp",
        "http://127.0.0.1:19303",
        "eval",
        "true",
    ]


@pytest.mark.parametrize(
    ("mode", "expected"),
    [
        ("active", {"painted": True, "reason": "two-raf", "visibility": "visible"}),
        (
            "suspended",
            {"painted": False, "reason": "raf-timeout", "visibility": "visible"},
        ),
        ("hidden", {"painted": False, "reason": "hidden", "visibility": "hidden"}),
    ],
)
def test_paint_settle_reports_two_frames_or_an_explicit_bounded_fallback(
    mode: str, expected: dict[str, object]
) -> None:
    # Arrange: execute the exact browser expression with controlled frame delivery.
    if not shutil.which("node"):
        pytest.skip("Node.js is needed to execute the browser settle expression")
    script = """
const source = process.argv[1];
const mode = process.argv[2];
globalThis.document = {visibilityState: mode === 'hidden' ? 'hidden' : 'visible'};
const pending = new Map();
let nextId = 1;
globalThis.requestAnimationFrame = (callback) => {
  const id = nextId++;
  if (mode === 'active') setTimeout(() => callback(), 0);
  else pending.set(id, callback);
  return id;
};
globalThis.cancelAnimationFrame = (id) => pending.delete(id);
(async () => {
  const result = await eval(source);
  process.stdout.write(JSON.stringify({...result, pendingFrames: pending.size}));
})().catch((error) => { console.error(error); process.exitCode = 1; });
"""

    # Act
    completed = subprocess.run(
        ["node", "-e", script, PAINT_SETTLE_JS, mode],
        capture_output=True,
        text=True,
        check=True,
        timeout=5,
    )
    observation = json.loads(completed.stdout)

    # Assert: fallback is not represented as a painted frame or left pending.
    assert observation == {**expected, "pendingFrames": 0}


def test_click_continues_after_unpainted_hover_without_claiming_ui_success(
    monkeypatch: pytest.MonkeyPatch, tmp_path
) -> None:
    # Arrange
    browser = GameBrowser(tmp_path)
    commands: list[tuple[str, ...]] = []
    observations: list[dict[str, object]] = []

    def evaluate(expression: str):
        if expression == PAINT_SETTLE_JS:
            result = {
                "painted": False,
                "reason": "raf-timeout",
                "visibility": "visible",
            }
            observations.append(result)
            return result
        assert "ui_trace.nodes.find" in expression
        return [17, 29]

    monkeypatch.setattr(browser, "ev", evaluate)
    monkeypatch.setattr(browser, "pw", lambda *args: commands.append(args))

    # Act
    browser.click("inventory.equip.9")

    # Assert: input is delivered; no UI/state assertion was forged or skipped.
    assert observations == [
        {"painted": False, "reason": "raf-timeout", "visibility": "visible"}
    ]
    assert commands == [
        (
            "wait-until",
            "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id===\"inventory.equip.9\"&&n.rect)",
            "--timeout",
            "10000",
        ),
        ("hover-at", "17", "29"),
        ("click-at", "17", "29", "--button", "left"),
    ]


def test_activate_reselects_once_after_transient_hidden_tab(
    monkeypatch: pytest.MonkeyPatch, tmp_path
) -> None:
    # Arrange
    browser = GameBrowser(tmp_path)
    state = tmp_path / '.pwright'
    state.mkdir()
    (state / 'state.json').write_text(json.dumps({'active_tab': 'tab_00000000'}))
    commands: list[tuple[str, ...]] = []

    def command(*args):
        commands.append(args)
        if args[0] == 'wait-until' and sum(
            call[0] == 'wait-until' for call in commands
        ) == 1:
            raise RuntimeError('tab temporarily hidden')

    monkeypatch.setattr(browser, 'pw', command)
    monkeypatch.setattr(browser, 'settle_paint', lambda: {
        'painted': True, 'reason': 'two-raf', 'visibility': 'visible',
    })

    # Act
    browser.activate()

    # Assert
    assert commands == [
        ('tab-select', 'tab_00000000'),
        ('wait-until', "document.visibilityState==='visible'", '--timeout', '3000'),
        ('tab-select', 'tab_00000000'),
        ('wait-until', "document.visibilityState==='visible'", '--timeout', '3000'),
    ]


def test_activate_retries_transient_cdp_reattach_on_the_same_tab(
    monkeypatch: pytest.MonkeyPatch, tmp_path
) -> None:
    # Arrange: the real two-account replay saw one Pwright reattach timeout,
    # yet failure diagnostics reattached to the same tab moments later.
    browser = GameBrowser(tmp_path)
    state = tmp_path / '.pwright'
    state.mkdir()
    (state / 'state.json').write_text(json.dumps({'active_tab': 'tab_00000000'}))
    commands: list[tuple[str, ...]] = []

    def command(*args):
        commands.append(args)
        if args[0] == 'tab-select' and len(commands) == 1:
            raise RuntimeError('failed to reattach tab: Timeout waiting for response')

    monkeypatch.setattr(browser, 'pw', command)
    monkeypatch.setattr(browser, 'settle_paint', lambda: {
        'painted': True, 'reason': 'two-raf', 'visibility': 'visible',
    })

    # Act
    browser.activate()

    # Assert: a retry does not open another tab or silently skip visibility.
    assert commands == [
        ('tab-select', 'tab_00000000'),
        ('tab-select', 'tab_00000000'),
        ('wait-until', "document.visibilityState==='visible'", '--timeout', '3000'),
    ]


def test_activate_fails_closed_with_diagnostics_after_one_reselect(
    monkeypatch: pytest.MonkeyPatch, tmp_path
) -> None:
    # Arrange
    browser = GameBrowser(tmp_path)
    state = tmp_path / '.pwright'
    state.mkdir()
    (state / 'state.json').write_text(json.dumps({'active_tab': 'tab_00000000'}))
    commands: list[tuple[str, ...]] = []

    def command(*args):
        commands.append(args)
        if args[0] == 'wait-until':
            raise RuntimeError('tab hidden')

    monkeypatch.setattr(browser, 'pw', command)
    monkeypatch.setattr(browser, 'ev', lambda _expression: {
        'visibility': 'hidden', 'focused': False, 'ready': 'complete',
    })
    monkeypatch.setattr(browser, 'settle_paint', lambda: pytest.fail('no paint while hidden'))

    # Act / Assert
    with pytest.raises(RuntimeError, match='did not become visible after one reselect') as error:
        browser.activate()
    assert "'visibility': 'hidden'" in str(error.value)
    assert [args[0] for args in commands] == [
        'tab-select', 'wait-until', 'tab-select', 'wait-until',
    ]


@pytest.mark.parametrize(
    "invalid",
    [
        True,
        {"painted": 1, "reason": "two-raf"},
        {"painted": True, "reason": "raf-timeout"},
    ],
)
def test_invalid_paint_settle_result_is_not_treated_as_success(
    monkeypatch: pytest.MonkeyPatch, tmp_path, invalid
) -> None:
    # Arrange
    browser = GameBrowser(tmp_path)
    monkeypatch.setattr(browser, "ev", lambda _expression: invalid)

    # Act / Assert
    with pytest.raises(RuntimeError, match="invalid paint settle result"):
        browser.settle_paint()


def test_the_about_page_a_mac_key_press_opened_is_closed() -> None:
    # Arrange
    pages = [
        {"id": "ABOUT", "type": "page", "url": "chrome://settings/help"},
        {"id": "GAME", "type": "page", "url": "http://web.example.test/"},
    ]
    asked: list[str] = []

    def fetch(cdp: str, path: str) -> str:
        asked.append(path)
        return json.dumps(pages)

    # Act
    closed = close_mac_about_pages("http://127.0.0.1:9223", fetch)

    # Assert
    assert closed == 1
    assert asked == ["/json/list", "/json/close/ABOUT"]


@pytest.mark.parametrize(("mac", "expected"), [(True, ["closed", "activated"]), (False, [])])
def test_only_a_mac_chrome_is_checked_after_a_key_press(
    monkeypatch: pytest.MonkeyPatch, tmp_path, mac, expected
) -> None:
    # Arrange
    steps: list[str] = []
    monkeypatch.setattr(
        subprocess, "run", lambda command, **_: subprocess.CompletedProcess(command, 0, "", "")
    )
    monkeypatch.setattr(
        "gameplay_browser.driver.close_mac_about_pages", lambda cdp: steps.append("closed") or 1
    )
    browser = GameBrowser(tmp_path)
    monkeypatch.setattr(browser, "on_mac", lambda: mac)
    monkeypatch.setattr(browser, "activate", lambda: steps.append("activated"))

    # Act
    browser.pw("press", "Escape")

    # Assert
    assert steps == expected
