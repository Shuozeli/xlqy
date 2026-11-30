import hashlib
import importlib.util
import inspect
import json
import re
import shutil
import subprocess
from pathlib import Path

import pytest


def load_module():
    script = Path(__file__).with_name("asset-selection-pwright.py")
    spec = importlib.util.spec_from_file_location("asset_selection_pwright", script)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


@pytest.mark.parametrize(
    ("mode", "expected_action"),
    [
        ("active", "攻击"),
        ("suspended-success", "攻击"),
        ("suspended-timeout", None),
    ],
)
def test_entity_snapshot_polling_survives_paused_animation_frames_and_times_out_with_context(
    mode: str, expected_action: str | None
) -> None:
    # Arrange: capture the exact expression and run it under a virtual clock.
    if not shutil.which("node"):
        pytest.skip("Node.js is needed to execute the browser polling expression")
    module = load_module()
    captured: list[str] = []

    class CaptureBrowser:
        def ev(self, expression: str) -> None:
            captured.append(expression)

    module.wait_for_entity_snapshot(
        CaptureBrowser(), "t.render_intent?.action==='攻击'"
    )
    assert len(captured) == 1
    script = """
const vm = require('node:vm');
const [source, mode, targetId] = process.argv.slice(1);
let now = 0, nextId = 1, reads = 0;
const timers = new Map(), pausedFrames = new Map();
const schedule = (callback, delay) => {
  const id = nextId++;
  timers.set(id, {id, at: now + delay, callback});
  return id;
};
const context = {
  performance: {now: () => now},
  setTimeout: (callback, delay) => schedule(callback, delay),
  clearTimeout: (id) => timers.delete(id),
  requestAnimationFrame: (callback) => {
    if (mode === 'active') return schedule(callback, 16);
    const id = nextId++;
    pausedFrames.set(id, callback);
    return id;
  },
  cancelAnimationFrame: (id) => {timers.delete(id); pausedFrames.delete(id);},
  window: {xlqy_render: () => {
    reads++;
    const action = mode === 'suspended-timeout' || now < (mode === 'active' ? 32 : 150)
      ? '跑步' : '攻击';
    return JSON.stringify({
      entities: [{id: targetId, name: '竹叶青', render_intent: {action}}],
      player: {action: '站立'},
    });
  }},
};
(async () => {
  let result = null, error = null;
  vm.runInNewContext(source, context).then(
    (value) => {result = value;},
    (failure) => {error = failure.message;},
  );
  for (let step = 0; step < 2000 && result === null && error === null; step++) {
    if (!timers.size) break;
    const task = [...timers.values()].sort((left, right) =>
      left.at - right.at || left.id - right.id)[0];
    timers.delete(task.id);
    now = task.at;
    task.callback();
    await Promise.resolve();
  }
  process.stdout.write(JSON.stringify({result, error, now, reads,
    pendingTimers: timers.size, pendingFrames: pausedFrames.size}));
})().catch((failure) => {console.error(failure); process.exitCode = 1;});
"""

    # Act
    completed = subprocess.run(
        ["node", "-e", script, captured[0], mode, module.NPC001_TARGET_ID],
        capture_output=True,
        text=True,
        check=True,
        timeout=5,
    )
    observation = json.loads(completed.stdout)

    # Assert: only the requested predicate can resolve; timeout is bounded and
    # includes the last observed target action, even with no rAF callbacks.
    assert observation["reads"] >= 2
    assert observation["pendingTimers"] == 0
    assert observation["pendingFrames"] == 0
    if expected_action is None:
        assert observation["result"] is None
        assert observation["now"] == 45000
        assert "entity snapshot timeout after 45000ms" in observation["error"]
        assert '"action":"跑步"' in observation["error"]
        assert "t.render_intent?.action==='攻击'" in observation["error"]
    else:
        assert observation["error"] is None
        assert observation["result"]["render_intent"]["action"] == expected_action
        assert observation["now"] < 45000


def test_entity_snapshot_starts_preview_in_same_eval_before_first_render_read():
    # Arrange: one browser expression must arm observation before the short
    # source Run can finish; no intervening Pwright process may miss it.
    if not shutil.which("node"):
        pytest.skip("Node.js is needed to execute the browser polling expression")
    module = load_module()
    captured: list[str] = []

    class CaptureBrowser:
        def ev(self, expression: str) -> None:
            captured.append(expression)

    command = "previewpetcombat " + module.ANIMAL017_TEMPLATE
    module.wait_for_entity_snapshot(
        CaptureBrowser(),
        "t?.name==='多目狼蛛'",
        initial_command=command,
    )
    assert len(captured) == 1
    script = """
const vm = require('node:vm');
const [source, targetId] = process.argv.slice(1);
const events = [];
const context = {
  performance: {now: () => 0}, setTimeout, clearTimeout,
  requestAnimationFrame: () => {throw new Error('unexpected delayed poll');},
  cancelAnimationFrame: () => {},
  window: {
    xlqy_cmd: (command) => events.push(['command', command]),
    xlqy_render: () => {
      events.push(['render']);
      return JSON.stringify({entities: [{id: targetId, name: '多目狼蛛'}],
        player: {action: '站立'}});
    },
  },
};
vm.runInNewContext(source, context).then(
  (target) => process.stdout.write(JSON.stringify({events, target})),
  (failure) => {console.error(failure); process.exitCode = 1;},
);
"""

    # Act
    completed = subprocess.run(
        ["node", "-e", script, captured[0], module.NPC001_TARGET_ID],
        capture_output=True,
        text=True,
        check=True,
        timeout=5,
    )
    observation = json.loads(completed.stdout)

    # Assert: the server-owned preview command fires once before the first
    # rendering sample, which resolves the expected source actor immediately.
    assert observation["events"] == [["command", command], ["render"]]
    assert observation["target"]["name"] == "多目狼蛛"


@pytest.mark.parametrize(
    ("mode", "expected_reason", "expected_any_attack"),
    [
        ("matched", "matched", True),
        ("wrong-sheet", "timeout", True),
        ("no-attack", "timeout", False),
    ],
)
def test_animal025_trace_captures_each_tick_across_commands_without_forcing_action(
    mode: str, expected_reason: str, expected_any_attack: bool
) -> None:
    # Arrange: run the browser-side probe under a virtual 45-second clock.
    # The page's render projection is the only changing input.
    if not shutil.which("node"):
        pytest.skip("Node.js is needed to execute the browser tracing expression")
    module = load_module()
    token = "test-animal025-trace"
    arm = module.arm_animal025_attack_trace_js(token)
    mark = module.mark_animal025_ground_click_js(token)
    read = module.read_animal025_attack_trace_js(token)
    assert "window.xlqy_cmd" not in arm
    assert "window.xlqy_render()" in arm
    script = r"""
const vm = require('node:vm');
const [arm, mark, read, mode, targetId, expectedSheet] = process.argv.slice(1);
let now = 0, nextId = 1, reads = 0;
const timers = new Map(), pausedFrames = new Map();
const schedule = (callback, delay) => {
  const id = nextId++;
  timers.set(id, {id, at: now + delay, callback});
  return id;
};
const context = {
  performance: {now: () => now},
  setTimeout: (callback, delay) => schedule(callback, delay),
  clearTimeout: (id) => timers.delete(id),
  requestAnimationFrame: (callback) => {
    if (mode !== 'no-attack') return schedule(callback, 16);
    const id = nextId++;
    pausedFrames.set(id, callback);
    return id;
  },
  cancelAnimationFrame: (id) => {timers.delete(id); pausedFrames.delete(id);},
  window: {xlqy_render: () => {
    reads++;
    const attacking = mode !== 'no-attack' && now >= 64;
    const sheet = mode === 'wrong-sheet' ? 'wrong-sheet' : expectedSheet;
    const action = attacking ? '攻击' : '跑步';
    return JSON.stringify({
      entities: [
        {id: targetId, name: '土狼', kind: 'enemy', source_hp: attacking ? 350 : 365,
          hp_max: 365, world_x: 9054, world_y: 12080,
          authoritative_world_x: 9054, authoritative_world_y: 12080,
          render_intent: {action, state: attacking ? 3 : 2, direction: 2,
            world_position: [9044 - now / 100, 12080],
            requested_url: `http://example/sprite/${sheet}?d=2&f=4`}},
        {id: 'entity/pet/test', name: '雪刃虎', kind: 'pet', source_hp: 39000,
          hp_max: 39163, world_x: 9000, world_y: 12080,
          authoritative_world_x: 9000, authoritative_world_y: 12080,
          render_intent: {action: '跑步', state: 2, direction: 6,
            world_position: [9039, 12080],
            requested_url: 'http://example/sprite/pet-sheet?d=6&f=7'}},
      ],
      player: {confirmed: [8736, 12080], source_life: 12484},
      last_action_seq: attacking ? 77 : 76,
      last_action: attacking ? {kind: 'basic_attack', result: 'accepted'}
        : {kind: 'equip', result: 'accepted'},
    });
  }},
};
const armed = vm.runInNewContext(arm, context);
schedule(() => vm.runInNewContext(mark, context), 32);
for (let step = 0; step < 10000 && !context.window.__xlqy_animal025_attack_trace.done;
    step++) {
  const task = [...timers.values()].sort((left, right) =>
    left.at - right.at || left.id - right.id)[0];
  if (!task) throw Error('trace stopped scheduling before completion');
  timers.delete(task.id);
  now = task.at;
  task.callback();
}
const trace = vm.runInNewContext(read, context);
process.stdout.write(JSON.stringify({armed, trace, now, reads,
  pendingTimers: timers.size, pendingTimes: [...timers.values()].map(t => t.at),
  pendingFrames: pausedFrames.size}));
"""

    # Act
    completed = subprocess.run(
        [
            "node",
            "-e",
            script,
            arm,
            mark,
            read,
            mode,
            module.NPC001_TARGET_ID,
            module.expected_sheet_id("animal025-attack-v2-with-original-direction"),
        ],
        capture_output=True,
        text=True,
        check=True,
        timeout=10,
    )
    observation = json.loads(completed.stdout)
    trace = observation["trace"]
    rows = [dict(zip(trace["fields"], row, strict=True)) for row in trace["samples"]]

    # Assert: all modes are bounded, every sample has the declared schema,
    # and seeing an arbitrary attack cannot pass the exact-atlas predicate.
    assert observation["armed"]["timeout_ms"] == 45000
    assert trace["done"] is True
    assert trace["reason"] == expected_reason
    assert trace["observed_any_attack"] is expected_any_attack
    assert trace["ground_click_ms"] == 32
    assert trace["post_click_deadline_armed"] is True
    assert observation["reads"] == len(rows)
    assert rows[0]["wolf_action"] == "跑步"
    assert rows[0]["pet_action"] == "跑步"
    assert rows[0]["wolf_hp"] == 365
    assert rows[0]["wolf_world_x"] == 9054
    assert rows[0]["wolf_visual_x"] == 9044
    assert rows[0]["player_hp"] == 12484
    assert trace["events"][0]["last_action"]["kind"] == "equip"
    assert observation["pendingTimers"] == 0, observation["pendingTimes"]
    assert observation["pendingFrames"] == 0
    if expected_reason == "matched":
        assert observation["now"] < 45000
        assert trace["matched_target"]["render_intent"]["action"] == "攻击"
        assert rows[-1]["wolf_sheet"] == module.expected_sheet_id(
            "animal025-attack-v2-with-original-direction"
        )
        assert rows[-1]["phase"] == "after-ground-click"
        assert rows[-1]["wolf_hp"] == 350
        assert trace["events"][-1]["last_action_seq"] == 77
    else:
        assert observation["now"] == 45032
        assert trace["matched_target"] is None
        assert trace["elapsed_ms"] == 45032
        assert len(rows) > 500


def test_client_dist_preflight_fails_before_chrome_launch(monkeypatch, tmp_path):
    # Arrange
    module = load_module()
    dist = tmp_path / "dist"
    work_dir = tmp_path / "browser-state"
    report = tmp_path / "report.json"
    monkeypatch.setattr(
        module.sys,
        "argv",
        [
            "asset-selection-pwright.py",
            "--url",
            "https://game.example.test/preview/",
            "--asset-base",
            "https://assets.example.test",
            "--work-dir",
            str(work_dir),
            "--out",
            str(report),
            "--client-dist",
            str(dist),
        ],
    )
    checked = []

    def reject_dist(path, url):
        checked.append((path, url))
        return ["wrong client dist"]

    def unexpected_launch(*_args, **_kwargs):
        raise AssertionError("Chrome must not start after a failed preflight")

    monkeypatch.setattr(module, "audit_served_dist", reject_dist)
    monkeypatch.setattr(module.subprocess, "run", unexpected_launch)
    monkeypatch.setattr(module, "GameBrowser", unexpected_launch)

    # Act / Assert
    with pytest.raises(RuntimeError, match="client-dist preflight failed"):
        module.main()
    assert checked == [
        (
            dist,
            "https://game.example.test/preview/?asset-base=https%3A%2F%2Fassets.example.test",
        )
    ]
    assert not work_dir.exists()
    assert not report.exists()


def test_actor_sheet_url_keeps_origin_and_uses_selected_sprite_id():
    # Arrange
    module = load_module()
    requested = "http://game.test:15023/sprite/abc123?d=4&f=2&fw=400&fh=300"

    # Act
    result = module.actor_sheet_url(requested)

    # Assert
    assert result == "http://game.test:15023/sheet/abc123"


def test_clear_ground_keeps_preferred_point_when_no_entity_is_in_hit_radius():
    # Arrange
    module = load_module()
    entities = [{"id": "far", "name": "远处 NPC", "screen_x": 200, "screen_y": -100}]

    # Act
    result = module.select_clear_ground_logical(entities)

    # Assert
    assert result["logical"] == [120, 400]
    assert result["clearance"] > 48


def test_clear_ground_moves_off_an_entity_at_the_preferred_world_point():
    # Arrange: the production pointer translates logical (120, 400) to the
    # world offset (-280, 100) and selects an entity within 36 pixels.
    module = load_module()
    entities = [
        {
            "id": "npc-268",
            "name": "source NPC",
            "screen_x": -280,
            "screen_y": 100,
        }
    ]

    # Act
    result = module.select_clear_ground_logical(entities)

    # Assert
    assert result["logical"] != [120, 400]
    assert result["clearance"] > 48
    assert result["nearest_entity"]["id"] == "npc-268"


def test_clear_ground_excludes_a_server_rejected_candidate():
    # Arrange
    module = load_module()
    rejected = {(120, 400)}

    # Act
    result = module.select_clear_ground_logical([], excluded=rejected)

    # Assert
    assert tuple(result["logical"]) not in rejected
    assert result["clearance"] == float("inf")


def test_ground_origin_wait_rejects_every_inflight_motion_state():
    # Arrange: execute the exact wait predicate against each motion flag.
    if not shutil.which("node"):
        pytest.skip("Node.js is needed to execute the browser wait expression")
    module = load_module()
    settled = {
        "moving": False,
        "path_waiting": False,
        "route_destination": None,
        "waypoints_remaining": 0,
        "run_active": False,
    }
    cases = [settled]
    for field, value in (
        ("moving", True),
        ("path_waiting", True),
        ("route_destination", [1000, 1000]),
        ("waypoints_remaining", 1),
        ("run_active", True),
    ):
        cases.append({**settled, field: value})
    script = (
        "const [expression, cases]=process.argv.slice(1);"
        "process.stdout.write(JSON.stringify(JSON.parse(cases).map(player=>{"
        "globalThis.window={xlqy_render:()=>JSON.stringify({player})};"
        "return eval(expression);})));"
    )

    # Act
    completed = subprocess.run(
        ["node", "-e", script, module.GROUND_ORIGIN_SETTLED, json.dumps(cases)],
        capture_output=True,
        text=True,
        check=True,
    )

    # Assert: only the fully settled player may be used as a click origin.
    assert json.loads(completed.stdout) == [True, False, False, False, False, False]


def test_clear_ground_waits_before_fresh_entity_sample_and_real_click():
    # Arrange
    module = load_module()
    calls = []

    class Browser:
        def wait(self, expression):
            calls.append(("wait", expression))

        def ev(self, expression):
            calls.append(("eval", expression))
            if len([call for call in calls if call[0] == "eval"]) == 1:
                return {
                    "canvas": {
                        "left": 0,
                        "top": 0,
                        "width": 800,
                        "height": 600,
                        "scale": 1,
                    },
                    "last_action_seq": 1,
                    "last_navigation_request": None,
                    "player_predicted": [1000, 1000],
                    "player_confirmed": [1000, 1000],
                    "dialogue_nodes": [],
                    "entities": [],
                }
            return {
                "last_action_seq": 1,
                "last_action": {"kind": "equip"},
                "last_navigation_request": [720, 1100],
                "click_witness": {
                    "client_x": 120,
                    "client_y": 400,
                    "navigation_before": None,
                },
                "click_events": 1,
                "player_predicted": [1000, 1000],
                "player_confirmed": [1000, 1000],
                "entities": [],
                "dialogue_nodes": [],
            }

        def pw(self, *args):
            calls.append(("pw", *args))

    # Act
    result = module.click_clear_ground(Browser())

    # Assert
    assert [call[0] for call in calls] == ["wait", "eval", "pw", "eval"]
    assert calls[0][1] == module.GROUND_ORIGIN_SETTLED
    assert calls[2] == ("pw", "click-at", "120", "400")
    assert result["logical"] == [120, 400]
    assert result["actual_navigation"] == [720, 1100]
    assert result["witnessed_click"] is True
    assert result["fresh_navigation"] is True


def test_clear_ground_dialogue_failure_reports_click_and_preclick_origin():
    # Arrange: reuse the real helper's click path, then simulate an NPC talk.
    module = load_module()

    class Browser:
        reads = 0

        def wait(self, expression):
            assert expression == module.GROUND_ORIGIN_SETTLED

        def ev(self, _expression):
            self.reads += 1
            if self.reads == 1:
                return {
                    "canvas": {
                        "left": 0,
                        "top": 0,
                        "width": 800,
                        "height": 600,
                        "scale": 1,
                    },
                    "last_action_seq": 1,
                    "player_predicted": [1000, 1000],
                    "player_confirmed": [1000, 1000],
                    "dialogue_nodes": [],
                    "entities": [],
                }
            return {
                "last_action_seq": 2,
                "last_action": {"kind": "interact", "target_id": "npc-218"},
                "last_navigation_request": [720, 1100],
                "player_predicted": [1000, 1000],
                "player_confirmed": [1000, 1000],
                "entities": [],
                "dialogue_nodes": [{"id": "dialogue", "visible": True}],
            }

        def pw(self, *args):
            assert args == ("click-at", "120", "400")

    # Act
    with pytest.raises(AssertionError) as failure:
        module.click_clear_ground(Browser())

    # Assert: the harness still rejects an accidental NPC interaction.
    diagnostic = failure.value.args[0]
    assert diagnostic["reason"] == "ground click opened dialogue"
    assert diagnostic["logical"] == [120, 400]
    assert diagnostic["viewport"] == [120, 400]
    assert diagnostic["player_predicted_before"] == [1000, 1000]
    assert diagnostic["after"]["last_action"]["target_id"] == "npc-218"


@pytest.mark.parametrize(
    ("mode", "expected_reason", "expected_time", "expected_navigation"),
    [
        ("paused-fresh", "fresh-navigation", 150, [720, 1100]),
        ("paused-stale", "timeout", 5000, [720, 1100]),
        ("paused-unwitnessed", "timeout", 5000, [720, 1100]),
    ],
)
def test_ground_click_observation_uses_timer_when_animation_frames_pause(
    mode, expected_reason, expected_time, expected_navigation
):
    # Arrange: run the exact pre-armed browser expressions with rAF suspended.
    if not shutil.which("node"):
        pytest.skip("Node.js is needed to execute the browser observation")
    module = load_module()
    arm = module.arm_ground_click_js("ground-click-test")
    observe = module.observe_ground_click_js("ground-click-test", 1)
    script = """
const vm = require('node:vm');
const [arm, observe, mode] = process.argv.slice(1);
let now = 0, nextId = 1, reads = 0;
const timers = new Map(), pausedFrames = new Map(), listeners = new Map();
const canvas = {getBoundingClientRect: () => ({
  left: 0, top: 0, width: 800, height: 600,
})};
const initialNavigation = mode === 'paused-stale' ? [720, 1100] : null;
const schedule = (callback, delay) => {
  const id = nextId++;
  timers.set(id, {id, at: now + delay, callback});
  return id;
};
const context = {
  performance: {now: () => now},
  setTimeout: (callback, delay) => schedule(callback, delay),
  clearTimeout: (id) => timers.delete(id),
  requestAnimationFrame: (callback) => {
    const id = nextId++;
    pausedFrames.set(id, callback);
    return id;
  },
  cancelAnimationFrame: (id) => pausedFrames.delete(id),
  document: {
    querySelector: (selector) => selector === '#game' ? canvas : null,
    addEventListener: (event, listener) => listeners.set(event, listener),
    removeEventListener: (event, listener) => {
      if (listeners.get(event) === listener) listeners.delete(event);
    },
  },
  window: {xlqy_render: () => {
    reads++;
    const navigation = mode !== 'paused-stale' && now >= 150
      ? [720, 1100] : initialNavigation;
    return JSON.stringify({
      last_action_seq: 1, last_action: {kind: 'equip'},
      player: {
        predicted: [1000, 1000], confirmed: [1000, 1000],
        last_navigation_request: navigation,
      },
      ui_trace: {nodes: []}, entities: [],
    });
  }},
};
(async () => {
  const before = vm.runInNewContext(arm, context);
  if (mode !== 'paused-unwitnessed') {
    listeners.get('pointerdown')({
      target: canvas, button: 0, clientX: 120, clientY: 400,
    });
  }
  let result = null, error = null;
  vm.runInNewContext(observe, context).then(
    (value) => {result = value;},
    (failure) => {error = failure.message;},
  );
  for (let step = 0; step < 200 && result === null && error === null; step++) {
    if (!timers.size) break;
    const task = [...timers.values()].sort((left, right) =>
      left.at - right.at || left.id - right.id)[0];
    timers.delete(task.id);
    now = task.at;
    task.callback();
    await Promise.resolve();
  }
  process.stdout.write(JSON.stringify({before, result, error, now, reads,
    pendingTimers: timers.size, pendingFrames: pausedFrames.size,
    listenerRemoved: !listeners.has('pointerdown'),
    probeRemoved: !context.window.__xlqy_ground_click_probe}));
})().catch((failure) => {console.error(failure); process.exitCode = 1;});
"""

    # Act
    completed = subprocess.run(
        ["node", "-e", script, arm, observe, mode],
        capture_output=True,
        text=True,
        check=True,
        timeout=5,
    )
    observation = json.loads(completed.stdout)

    # Assert: a suspended rAF cannot hang the observer, and a stale request
    # remains stale even when it equals the plausible ground-click destination.
    assert observation["error"] is None
    assert observation["reads"] >= 2
    assert observation["now"] == expected_time
    assert observation["result"]["observation_reason"] == expected_reason
    assert observation["result"]["last_navigation_request"] == expected_navigation
    if mode == "paused-unwitnessed":
        assert observation["result"]["click_events"] == 0
        assert observation["result"]["click_witness"] is None
    else:
        assert observation["result"]["click_events"] == 1
        assert observation["result"]["click_witness"]["client_x"] == 120
        assert observation["result"]["click_witness"]["client_y"] == 400
        assert observation["result"]["click_witness"]["navigation_before"] == (
            [720, 1100] if mode == "paused-stale" else None
        )
    assert observation["pendingTimers"] == 0
    assert observation["pendingFrames"] == 0
    assert observation["listenerRemoved"] is True
    assert observation["probeRemoved"] is True


@pytest.mark.parametrize("mode", ["stale", "unwitnessed"])
def test_clear_ground_rejects_navigation_without_this_click_even_if_geometry_matches(
    mode,
):
    # Arrange: either an earlier click left the destination expected now or
    # unrelated code changed it without a canvas pointerdown.
    module = load_module()

    class Browser:
        def __init__(self):
            self.reads = 0
            self.clicks = []

        def wait(self, expression):
            assert expression == module.GROUND_ORIGIN_SETTLED

        def ev(self, _expression):
            self.reads += 1
            if self.reads % 2:
                return {
                    "canvas": {
                        "left": 0,
                        "top": 0,
                        "width": 800,
                        "height": 600,
                        "scale": 1,
                    },
                    "last_action_seq": 1,
                    "last_navigation_request": (
                        [720, 1100] if mode == "stale" else None
                    ),
                    "player_predicted": [1000, 1000],
                    "player_confirmed": [1000, 1000],
                    "dialogue_nodes": [],
                    "entities": [],
                }
            x, y = self.clicks[-1]
            return {
                "last_action_seq": 1,
                "last_action": {"kind": "equip"},
                "last_navigation_request": [720, 1100],
                "click_witness": (
                    {
                        "client_x": x,
                        "client_y": y,
                        "navigation_before": [720, 1100],
                    }
                    if mode == "stale"
                    else None
                ),
                "click_events": 1 if mode == "stale" else 0,
                "player_predicted": [1000, 1000],
                "player_confirmed": [1000, 1000],
                "entities": [],
                "dialogue_nodes": [],
            }

        def pw(self, command, x, y):
            assert command == "click-at"
            self.clicks.append((int(x), int(y)))

    browser = Browser()

    # Act
    with pytest.raises(AssertionError) as failure:
        module.click_clear_ground(browser)

    # Assert: the first attempt satisfies the old geometry gates, but lacks
    # either freshness or a witnessed pointerdown and cannot be accepted.
    diagnostic = failure.value.args[0]
    first = diagnostic["attempts"][0]
    assert diagnostic["reason"] == "no accepted clear ground click"
    assert len(browser.clicks) == 4
    assert first["actual_navigation"] == [720, 1100]
    assert first["navigation_error"] == 0
    assert first["entity_clearance"] == float("inf")
    assert first["witnessed_click"] is (mode == "stale")
    assert first["fresh_navigation"] is False


def test_ground_navigation_expectation_uses_predicted_player_as_camera_origin():
    # Arrange
    module = load_module()
    predicted = [7_683.0, 7_988.0]
    logical = [120, 400]

    # Act
    result = module.expected_ground_navigation(predicted, logical)

    # Assert
    assert result == [7_403.0, 8_088.0]


def test_ground_navigation_accepts_click_origin_across_inflight_player_motion():
    # Arrange: the pointer snapshot and real CDP mouse event straddle one
    # source movement interval, while the selected logical offset stays fixed.
    module = load_module()
    before = [16_779.21875, 11_856.0]
    after = [16_700.0, 11_856.0]
    logical = [120, 400]
    actual_navigation = [16_427.916015625, 11_955.7890625]
    offset = [logical[0] - 400, logical[1] - 300]

    # Act
    inferred_origin = [
        actual_navigation[0] - offset[0],
        actual_navigation[1] - offset[1],
    ]
    error = module.point_to_segment_distance(inferred_origin, before, after)

    # Assert
    assert error < 1


def test_ground_navigation_tolerance_covers_one_extra_source_motion_interval():
    # Arrange: the real Animal017 failure sampled one source-motion step while
    # the input adapter used the immediately following bounded step.
    module = load_module()
    before = [9_610.83984375, 11_632.0]
    after = [9_579.419921875, 11_632.0]
    inferred_click_origin = [9_533.4013671875, 11_631.5791015625]

    # Act
    error = module.point_to_segment_distance(inferred_click_origin, before, after)
    tolerance = module.navigation_origin_tolerance(before, after)

    # Assert
    assert error == 46.02047947404631
    assert tolerance == 63.419921875
    assert error <= tolerance


def test_ground_navigation_tolerance_rejects_an_unrelated_pointer_origin():
    # Arrange
    module = load_module()
    before = [16_779.0, 11_856.0]
    after = [16_700.0, 11_856.0]
    unrelated_click_origin = [16_700.0, 12_000.0]

    # Act
    error = module.point_to_segment_distance(unrelated_click_origin, before, after)
    tolerance = module.navigation_origin_tolerance(before, after)

    # Assert
    assert tolerance == 64
    assert error == 144
    assert error > tolerance


def test_ground_navigation_origin_accepts_an_interframe_server_reconciliation():
    # Arrange: a real pointer event lands after the local prediction rolls
    # back to the confirmed server path and before the following render sample.
    module = load_module()
    origin = [9_547.322265625, 11_631.5791015625]
    predicted_before = [9_609.3193359375, 11_632.0]
    predicted_after = [9_609.0595703125, 11_632.0]
    confirmed_before = [9_536.0, 11_632.0]
    confirmed_after = [9_568.0, 11_632.0]

    # Act
    error = module.navigation_origin_error(
        origin,
        predicted_before,
        predicted_after,
        confirmed_before,
        confirmed_after,
    )

    # Assert
    assert error < 1


def test_ground_navigation_origin_rejects_a_point_outside_both_position_tracks():
    # Arrange
    module = load_module()
    unrelated = [9_547.0, 11_800.0]

    # Act
    error = module.navigation_origin_error(
        unrelated,
        [9_609.0, 11_632.0],
        [9_608.0, 11_632.0],
        [9_536.0, 11_632.0],
        [9_568.0, 11_632.0],
    )

    # Assert
    assert error == 168
    assert error > module.navigation_origin_tolerance(
        [9_609.0, 11_632.0], [9_608.0, 11_632.0]
    )


def test_ground_navigation_rejects_an_unrelated_entity_destination():
    # Arrange
    module = load_module()
    player_motion = ([16_779.0, 11_856.0], [16_700.0, 11_856.0])
    unrelated_click_origin = [16_700.0, 12_000.0]

    # Act
    error = module.point_to_segment_distance(unrelated_click_origin, *player_motion)

    # Assert
    assert error == 144


def test_ground_navigation_clearance_rejects_an_entity_destination():
    # Arrange
    module = load_module()
    destination = [7_403.0, 8_088.0]
    snapshots = [
        [{"id": "npc-268", "world_x": 7_403.0, "world_y": 8_088.0}],
        [{"id": "npc-268", "world_x": 7_405.0, "world_y": 8_088.0}],
    ]

    # Act
    clearance = module.navigation_entity_clearance(destination, snapshots)

    # Assert
    assert clearance == 0


def test_ground_navigation_clearance_accepts_entity_free_ground():
    # Arrange
    module = load_module()
    destination = [7_403.0, 8_088.0]
    snapshots = [
        [{"id": "npc-268", "world_x": 7_503.0, "world_y": 8_088.0}],
        [{"id": "npc-268", "world_x": 7_501.0, "world_y": 8_088.0}],
    ]

    # Act
    clearance = module.navigation_entity_clearance(destination, snapshots)

    # Assert
    assert clearance == 98


def test_approach_ground_preferred_moves_toward_an_offscreen_entity():
    # Arrange: this is the failed multi-eyed-spider geometry. A fixed
    # lower-left click moved away and left the monster outside its chase leash.
    module = load_module()
    entity = {"screen_x": 633.52001953125, "screen_y": -32.0}

    # Act
    result = module.approach_ground_preferred(entity)

    # Assert: the bounded point moves right toward the monster while remaining
    # inside the 800x600 source plane and well short of the actor itself.
    assert result == (650, 287)


def test_approach_ground_preferred_rejects_a_zero_relative_vector():
    # Arrange
    module = load_module()

    # Act / Assert
    try:
        module.approach_ground_preferred({"screen_x": 0, "screen_y": 0})
    except ValueError as error:
        assert str(error) == "cannot derive an approach point from a zero vector"
    else:
        raise AssertionError("zero relative vectors must not invent a direction")


def test_animal017_run_is_captured_before_any_ground_click_or_separate_wait():
    # Arrange: the source spider can finish its short approach before a second
    # browser round trip, and a clear-ground click may still hit source terrain.
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('report["animal016_attack_sheet"] = animal016_attack_sheet')
    end = source.index('report["animal017_attack_consumer"]', start)
    flow = source[start:end]

    # Act
    run_index = flow.index('report["animal017_run_before_approach"]')
    preview_index = flow.index('initial_command="previewpetcombat "')
    click_index = flow.index("animal017_ground = click_clear_ground(")

    # Assert: command and polling belong to one eval; Run precedes the later
    # optional approach click and retains the original CHR/atlas identity.
    assert run_index < preview_index < click_index
    assert "animal017_separation_ground" not in flow
    assert "t.chr_file==='/char/地图/华东/花雨洞/多目狼蛛.chr'" in flow
    assert 'browser.pw("click-at"' not in flow


def test_animal017_approach_recomputes_target_after_run_and_atlas_fetch():
    # Arrange: the spider moves during Run and the atlas fetch; the earlier
    # running target cannot safely determine the later optional click point.
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal017_approach_preferred =")
    flow = source[
        start - 700 : source.index('report["animal017_attack_consumer"]', start)
    ]

    # Act
    wait_index = flow.index("wait_for_ground_origin(browser)")
    fresh_target_index = flow.index("animal017_settled_target = browser.ev(")
    preferred_index = flow.index("approach_ground_preferred(")
    click_index = flow.index("animal017_ground = click_clear_ground(")

    # Assert
    assert wait_index < fresh_target_index < preferred_index < click_index
    assert "approach_ground_preferred(\n            animal017_settled_target" in flow


def test_generated_account_also_yields_a_source_safe_character_name():
    # Arrange
    module = load_module()

    # Act
    accounts = [module.new_account_id() for _ in range(32)]

    # Assert
    assert all(re.fullmatch(r"as[0-9]{8}", account) for account in accounts)
    assert all(re.fullmatch(r"As[0-9]{8}", "As" + account[2:]) for account in accounts)


def test_actor_sheet_url_keeps_mutable_asset_revision():
    # Arrange
    module = load_module()
    requested = (
        "http://game.test:15023/sprite/abc123?asset-revision=3&d=4&f=2&fw=400&fh=300"
    )

    # Act
    result = module.actor_sheet_url(requested)

    # Assert
    assert result == "http://game.test:15023/sheet/abc123?asset-revision=3"


def test_runtime_url_injects_the_explicit_asset_base():
    # Arrange
    module = load_module()
    requested = "http://files.tailnet:9391/game/?server-port=15133&debug-simulation=1"

    # Act
    result = module.runtime_url(requested, "http://game.tailnet:15133/")

    # Assert
    assert result == (
        "http://files.tailnet:9391/game/?server-port=15133&debug-simulation=1"
        "&asset-base=http%3A%2F%2Fgame.tailnet%3A15133"
    )


def test_runtime_url_rejects_a_conflicting_asset_base():
    # Arrange
    module = load_module()
    requested = "http://files.tailnet:9391/game/?asset-base=http://wrong.test"

    # Act
    try:
        module.runtime_url(requested, "http://game.tailnet:15133")
    except ValueError as error:
        failure = str(error)
    else:
        failure = None

    # Assert
    assert failure == (
        "runtime URL asset-base conflicts with the explicit --asset-base"
    )


def test_npc002_stand_v2_is_bound_to_the_strict_asset_path():
    # Arrange
    module = load_module()

    # Act
    sheet_id = module.expected_sheet_id("npc002-stand-v2")

    # Assert
    assert sheet_id == "01d700475be209c7069c"
    assert module.EXPECTED_ASSETS["npc002-stand-v2"][1] == (
        "1947fb38ddebb6ef4fdf7576236d5ffbc9473ff347b2ecea94928614fc6b0fe9"
    )


def test_npc002_run_v2_is_bound_to_the_promoted_strict_asset_path():
    # Arrange
    module = load_module()

    # Act
    sheet_id = module.expected_sheet_id("npc002-run-v2")

    # Assert
    assert sheet_id == "7fb263116af2c55e2b25"
    assert module.EXPECTED_ASSETS["npc002-run-v2"][1] == (
        "6319cf0eceefcf95b4eae7b118b967135572346a5180ce09a9142bfbba7ee96c"
    )


def test_npc003_attack_v2_is_bound_to_the_promoted_strict_asset_path():
    # Arrange
    module = load_module()

    # Act
    sheet_id = module.expected_sheet_id("npc003-attack-v2")

    # Assert
    assert module.NPC003_TEMPLATE == "npc-template/npc-list/张大头"
    assert sheet_id == "a23692130618079c8b9f"
    assert module.EXPECTED_ASSETS["npc003-attack-v2"][1] == (
        "b3da10eec6ea34dde00d864675a8b9b8b6c772fbfc492d15273732373ce50c7f"
    )


def test_npc003_stand_v2_is_bound_to_the_promoted_strict_asset_path():
    # Arrange
    module = load_module()

    # Act
    sheet_id = module.expected_sheet_id("npc003-stand-v2")

    # Assert
    assert module.NPC003_TEMPLATE == "npc-template/npc-list/张大头"
    assert sheet_id == "e396509791f959a97169"
    assert module.EXPECTED_ASSETS["npc003-stand-v2"][1] == (
        "3c823afa068c2547b8bc43b67a6e6ab694c3fb639b294dd5841bb1e4ad063b4f"
    )


def test_npc003_run_v2_is_bound_to_the_promoted_strict_asset_path():
    # Arrange
    module = load_module()

    # Act
    sheet_id = module.expected_sheet_id("npc003-run-v2")

    # Assert
    assert module.NPC003_TEMPLATE == "npc-template/npc-list/张大头"
    assert sheet_id == "f51466f3b8acaebff19b"
    assert module.EXPECTED_ASSETS["npc003-run-v2"][1] == (
        "1d14410892a0614730e98c88cb6f8b77c769306c5588aa38713f6b3d7a796603"
    )


def test_npc003_death_v2_is_bound_to_the_promoted_strict_asset_path():
    # Arrange
    module = load_module()

    # Act
    sheet_id = module.expected_sheet_id("npc003-death-v2")

    # Assert
    assert module.NPC003_TEMPLATE == "npc-template/npc-list/张大头"
    assert sheet_id == "bed66472923c97d05ce9"
    assert module.EXPECTED_ASSETS["npc003-death-v2"][1] == (
        "689946aa69668dea1ab2e6666a8e9428787dc4b7512a20b6962669990196d6f2"
    )


def test_npc004_attack_v2_is_bound_to_the_promoted_strict_asset_path():
    # Arrange
    module = load_module()

    # Act
    sheet_id = module.expected_sheet_id("npc004-attack-v2")

    # Assert
    assert module.NPC004_TEMPLATE == "npc-template/npc-list/魔盗"
    assert module.NPC004_NAME == "魔盗"
    assert sheet_id == "8949c3f5c6ba79161ae3"
    assert module.EXPECTED_ASSETS["npc004-attack-v2"][1] == (
        "a17d460a9a772c725fc2e4ed52eb935284b65b54dd60d2648977312cd3de644b"
    )


def test_npc004_stand_v2_is_bound_to_the_promoted_strict_asset_path():
    # Arrange
    module = load_module()

    # Act
    sheet_id = module.expected_sheet_id("npc004-stand-v2")

    # Assert
    assert module.NPC004_TEMPLATE == "npc-template/npc-list/魔盗"
    assert module.NPC004_NAME == "魔盗"
    assert sheet_id == "36ab5052a8389cbcb4fd"
    assert module.EXPECTED_ASSETS["npc004-stand-v2"][1] == (
        "86ebb28702c3a5ecfb1ec852bc2f693dde43c26215e69bb9c391203a56f0a7a3"
    )


def test_npc004_run_v2_is_bound_to_the_promoted_strict_asset_path():
    # Arrange
    module = load_module()

    # Act
    sheet_id = module.expected_sheet_id("npc004-run-v2")

    # Assert
    assert module.NPC004_TEMPLATE == "npc-template/npc-list/魔盗"
    assert module.NPC004_NAME == "魔盗"
    assert sheet_id == "eba0baf648ce0dfe3751"
    assert module.EXPECTED_ASSETS["npc004-run-v2"][1] == (
        "a003450d0bc6a735c9952be1ab83de12a6bdcdb3d66d824339daf2440d0fcaab"
    )


def test_npc004_death_v2_is_bound_to_the_promoted_strict_asset_path():
    # Arrange
    module = load_module()

    # Act
    sheet_id = module.expected_sheet_id("npc004-death-v2")

    # Assert
    assert module.NPC004_TEMPLATE == "npc-template/npc-list/魔盗"
    assert module.NPC004_NAME == "魔盗"
    assert sheet_id == "91a3f4d2ecf1b79feb00"
    assert module.EXPECTED_ASSETS["npc004-death-v2"][1] == (
        "148ebd50fac377ff4692b8fa04e47439df7b8f88af2c41e62ed9965aea96dd71"
    )


def test_npc005_death_v2_is_bound_to_an_exact_canonical_consumer():
    # Arrange
    module = load_module()

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["npc005-death-v2"]

    # Assert
    assert module.NPC005_TEMPLATE == "npc-template/npc-list/衡山匪王"
    assert module.NPC005_NAME == "衡山匪王"
    assert relative == "enemies/sheets/addefac273eec51a792a.png"
    assert expected_hash == (
        "dcda6068e0ace9b03e95230f1831aacaab6dac38a9d9c2a2ca042564a520fb91"
    )


def test_npc005_stand_v2_is_bound_to_the_same_exact_canonical_consumer():
    # Arrange
    module = load_module()

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["npc005-stand-v2"]

    # Assert
    assert module.NPC005_TEMPLATE == "npc-template/npc-list/衡山匪王"
    assert module.NPC005_NAME == "衡山匪王"
    assert relative == "enemies/sheets/e4dda4914cfad9c6ed5f.png"
    assert expected_hash == (
        "6c5d3c6bab5fd5d7c2a1e88e3c4b601e13cf663da9e953c8e087a071ebc97ed5"
    )


def test_npc005_run_v2_is_bound_to_the_same_exact_canonical_consumer():
    # Arrange
    module = load_module()

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["npc005-run-v2"]

    # Assert
    assert module.NPC005_TEMPLATE == "npc-template/npc-list/衡山匪王"
    assert module.NPC005_NAME == "衡山匪王"
    assert relative == "enemies/sheets/edc89fbc42146236fd12.png"
    assert expected_hash == (
        "dca3cc9471858759ec9be751f5d59f03794f119577aff5f77bed373da5830c01"
    )


def test_task001_attack_v2_is_bound_to_the_canonical_tree_spirit_consumer():
    # Arrange
    module = load_module()

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task001-attack-v2"]

    # Assert
    assert module.TASK001_TEMPLATE == "npc-template/npc-list/树精"
    assert module.TASK001_NAME == "树精"
    assert relative == "enemies/sheets/c09aa823f60ac951145b.png"
    assert expected_hash == (
        "9f904d3b5699543b168de72891e7a7e143b36b1b2049c34f2c032d86ce2f26f5"
    )


def test_task001_stand_v2_is_bound_to_all_canonical_tree_spirit_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/木魈.chr",
        "/char/任务/树精.chr",
        "/Char/地图/华中/武当山/古木精.chr",
        "/Char/地图/华中/武陵源/桃树精.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task001-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert module.TASK001_TEMPLATE == "npc-template/npc-list/树精"
    assert module.TASK001_NAME == "树精"
    assert relative == "enemies/sheets/feeee18078e8dd537b5f.png"
    assert expected_hash == (
        "bf0160a8a71a188194c1a542cfbb78816b81febb4c437900e03172e4cdcde317"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\001站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "fb7731a2c8d7bf126daf9033b567b4a9e1dda36b78ea4081fee8c545f662e602"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)


def test_task001_run_v2_is_bound_to_all_canonical_tree_spirit_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/木魈.chr",
        "/char/任务/树精.chr",
        "/Char/地图/华中/武当山/古木精.chr",
        "/Char/地图/华中/武陵源/桃树精.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task001-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert module.TASK001_TEMPLATE == "npc-template/npc-list/树精"
    assert module.TASK001_NAME == "树精"
    assert relative == "enemies/sheets/478721698cae548dd8ae.png"
    assert expected_hash == (
        "c8b3b8259bbff80c16364acd3f3d6b3ba87ae252506e63123c19c3bb2e5fb183"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\001行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "2414e83f4ecac1fefb628c06f154d938ac2bb0435d5806e68f331f6c0b828202"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)


def test_task001_death_v2_is_bound_to_all_canonical_tree_spirit_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/木魈.chr",
        "/char/任务/树精.chr",
        "/Char/地图/华中/武当山/古木精.chr",
        "/Char/地图/华中/武陵源/桃树精.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task001-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert module.TASK001_TEMPLATE == "npc-template/npc-list/树精"
    assert module.TASK001_NAME == "树精"
    assert relative == "enemies/sheets/4a84375b99cfa9857ecd.png"
    assert expected_hash == (
        "1877ab9171543d8964298b2b76b3262f5ff35abb0c044758f1a6fa6ddf504a80"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\001死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "8ea7143bb32e11338ed3ce01b9e0b1f17d0348dbdde97c47110222d71e9e0ccf"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)


def test_task003_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/任务/华府家丁.chr",
        "/char/任务/赵虎.chr",
        "/Char/地图/华中/衡山/土匪.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task003-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.TASK003_TEMPLATE == "npc-template/npc-list/赵虎"
    assert module.TASK003_NAME == "赵虎"
    assert relative == "enemies/sheets/6f7dbedc66c877cb6e49.png"
    assert expected_hash == (
        "885e2fb3e98d8a3c45947659dcc55fc87e1888e9f19ec27a33ad8cd198d1916e"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\003攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "66c11c59a889ba335b342b8cf963510168acb14386e249d5647e1f7d4a783f1f"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)


def test_task003_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/任务/华府家丁.chr",
        "/char/任务/赵虎.chr",
        "/Char/地图/华中/衡山/土匪.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task003-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert module.TASK003_TEMPLATE == "npc-template/npc-list/赵虎"
    assert module.TASK003_NAME == "赵虎"
    assert relative == "enemies/sheets/0bb623c0cf8fa0b7626e.png"
    assert expected_hash == (
        "0409f16dab4a4f16e46380f93585d33799ed7336fa3f809d16e3f8b603ab201d"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\003站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "5273bc8c69a9860df3090f6c82d281a934bcf4a660ffe0e9f28af1a8ccb4fa37"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)


def test_task003_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/任务/华府家丁.chr",
        "/char/任务/赵虎.chr",
        "/Char/地图/华中/衡山/土匪.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task003-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert module.TASK003_TEMPLATE == "npc-template/npc-list/赵虎"
    assert module.TASK003_NAME == "赵虎"
    assert relative == "enemies/sheets/dbfe1a559200a4823608.png"
    assert expected_hash == (
        "9a582f337754510d25b96f4b9cb11c174a601bfed781a4a7b44db19ea55faa57"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\003行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "572581d67d74671eea5f0f9e318b1aaebf4f31071143350af17c711af59bbe0e"
        for layer in layers
    )
    assert all(layer["frame_count"] == 72 for layer in layers)


def test_task003_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/任务/华府家丁.chr",
        "/char/任务/赵虎.chr",
        "/Char/地图/华中/衡山/土匪.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task003-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert module.TASK003_TEMPLATE == "npc-template/npc-list/赵虎"
    assert module.TASK003_NAME == "赵虎"
    assert relative == "enemies/sheets/8c320a8451f40a41728d.png"
    assert expected_hash == (
        "394b409d5b4a836651d90c2bfa67281cb2cacee8b80e2a1e4bcaf0ca1853b3f2"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\003死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "00b5387284a9e7cbb069aff904194f0f86d3ad5094f22c7f8b04a99629fd1a20"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)


def test_task004_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/盖喜.chr",
        "/Char/地图/华中/武陵源/红衣响马.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task004-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.TASK004_TEMPLATE == "npc-template/npc-list/盖喜"
    assert module.TASK004_NAME == "盖喜"
    assert relative == "enemies/sheets/4fe11a8e719fe5d90ce1.png"
    assert expected_hash == (
        "3d7b3df562c20d7e6491379b45d91b069cac4f9f41fcd2c8303cd2900d612702"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\004攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "d03953a04c429be59f4e839703ffdbf775df9fc2edf0b2cc0a4bf9b132cbfb8f"
        for layer in layers
    )
    assert all(layer["frame_count"] == 88 for layer in layers)
    assert all(layer["frames_per_direction"] == 11 for layer in layers)


def test_task004_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/盖喜.chr",
        "/Char/地图/华中/武陵源/红衣响马.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task004-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert module.TASK004_TEMPLATE == "npc-template/npc-list/盖喜"
    assert module.TASK004_NAME == "盖喜"
    assert relative == "enemies/sheets/aebce992d3559111a1d7.png"
    assert expected_hash == (
        "9335719cbe630db578498829fafbc1c90b5713c6f1019add35edcf3f456e859c"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\004站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "30894c2d99ce51f356fbaba33eefd5c5f83800ddc986cd24c92c91b9a7bd6637"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_task004_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/盖喜.chr",
        "/Char/地图/华中/武陵源/红衣响马.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task004-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert module.TASK004_TEMPLATE == "npc-template/npc-list/盖喜"
    assert module.TASK004_NAME == "盖喜"
    assert relative == "enemies/sheets/1b64bf45df405a19c418.png"
    assert expected_hash == (
        "dd7e142fbca778ba1af6237344fea30d66eebccd7317e9120bea6b7fb6cb721e"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\004行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "fc205b0ffd7c68550558c3cb9abe0bb9313cccbb009c8044117569a9f0c83756"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_task004_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/盖喜.chr",
        "/Char/地图/华中/武陵源/红衣响马.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task004-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert module.TASK004_TEMPLATE == "npc-template/npc-list/盖喜"
    assert module.TASK004_NAME == "盖喜"
    assert relative == "enemies/sheets/f0a3133d00209a033f66.png"
    assert expected_hash == (
        "8369ff86684dac3eac5e714d280602049a48ecff94b2dc707cb0b12ff2cc60b0"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\004死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "10d712a4ce8758fd4664aae5ba7bc05341e921bcd8bf138dc3c34811b025cf68"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_task005_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/刑无量.chr",
        "/char/任务/妖道.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task005-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.TASK005_TEMPLATE == "npc-template/npc-list/刑无量"
    assert module.TASK005_NAME == "刑无量"
    assert relative == "enemies/sheets/924e1653fbd98ba94e96.png"
    assert expected_hash == (
        "305423552fec4f5dea786855d19934461b9d5f3f46af3a293d97678dd6dcfbcb"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\005攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "2846d605b7e1b51097a320d3e7756d1efedcf847a17f974680bc63c229f37fdf"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_task005_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/刑无量.chr",
        "/char/任务/妖道.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task005-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert module.TASK005_TEMPLATE == "npc-template/npc-list/刑无量"
    assert module.TASK005_NAME == "刑无量"
    assert relative == "enemies/sheets/73b7998247275c78cd09.png"
    assert expected_hash == (
        "03cdf589bae572ea4b4615387faab54cfffa172962cf944a46180330fc16c1ae"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\005站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "49963b5abfb4fe92e5f4af1a069d0b91ee2ddb0b6f8ed0bbf01b1fdc43b7bc99"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_task005_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/刑无量.chr",
        "/char/任务/妖道.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task005-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert module.TASK005_TEMPLATE == "npc-template/npc-list/刑无量"
    assert module.TASK005_NAME == "刑无量"
    assert relative == "enemies/sheets/5aa033c5b57179e95a2e.png"
    assert expected_hash == (
        "bf9ec8976af9d0633364a9d11134ab47339a5d6a9cca7f490079ae5f29a825e7"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\005行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "3eac478d3708608448e77601294961bf4bf6a0efff8e280e94f2e127c324c7d0"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_task005_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/刑无量.chr",
        "/char/任务/妖道.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task005-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/33443160473a1ac921b0.png"
    assert expected_hash == (
        "c0514f2d419803e829ffc5c8f4a09244659e6cc4bbd8de8b1d487e832d311239"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\005死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "60aae257a7eba15875e7d0f123d8c05906d87442f906c77b1bdba1c5bb516ed2"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_task006_attack_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    visual = "/char/任务/强盗无踪.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task006-attack-v2"]
    layer = manifest["visuals"][visual]["actions"]["攻击"]

    # Assert
    assert module.TASK006_TEMPLATE == "npc-template/npc-list/强盗无踪"
    assert module.TASK006_NAME == "强盗无踪"
    assert relative == "enemies/sheets/57526edb33615936d906.png"
    assert expected_hash == (
        "48985e46355f630f34325148cdde9c59928bc109702b1407f5a7bf05437378ca"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\任务\\006攻击.Img"
    assert layer["image_digest"] == (
        "132d9e2c59bd72b242c93b3ee6ebd9c2f174171fa0ee2d26f8a732125510b34c"
    )
    assert layer["frame_count"] == 80
    assert layer["frames_per_direction"] == 10


def test_task006_stand_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    visual = "/char/任务/强盗无踪.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task006-stand-v2"]
    layer = manifest["visuals"][visual]["actions"]["站立"]

    # Assert
    assert module.TASK006_TEMPLATE == "npc-template/npc-list/强盗无踪"
    assert module.TASK006_NAME == "强盗无踪"
    assert relative == "enemies/sheets/124a842a8d7d33d81483.png"
    assert expected_hash == (
        "933155e3a7361c7ad49dec629d0a3a77954f31b1c50a4ec5d2a1df1aa8e201be"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\任务\\006站立.Img"
    assert layer["image_digest"] == (
        "b5f7c7e30a17adc0c5f77ec85d5397dc8d4c3e6b79bfe5c3c37a0adfda66e9c5"
    )
    assert layer["frame_count"] == 80
    assert layer["frames_per_direction"] == 10


def test_task006_run_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    visual = "/char/任务/强盗无踪.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task006-run-v2"]
    layer = manifest["visuals"][visual]["actions"]["跑步"]

    # Assert
    assert module.TASK006_TEMPLATE == "npc-template/npc-list/强盗无踪"
    assert module.TASK006_NAME == "强盗无踪"
    assert relative == "enemies/sheets/e7bb72698d2122e31493.png"
    assert expected_hash == (
        "9a1d6255098cceefb2f617de092bd1bed7a181b37440a4d4082521a8c8a1af2e"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\任务\\006行走.Img"
    assert layer["image_digest"] == (
        "106503e8c02a239721fa9eb253e4bb88a2f87ec9ed8838acf6d82e0bb1180b0b"
    )
    assert layer["frame_count"] == 80
    assert layer["frames_per_direction"] == 10


def test_task006_death_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    visual = "/char/任务/强盗无踪.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task006-death-v2"]
    layer = manifest["visuals"][visual]["actions"]["死亡"]

    # Assert
    assert module.TASK006_TEMPLATE == "npc-template/npc-list/强盗无踪"
    assert module.TASK006_NAME == "强盗无踪"
    assert relative == "enemies/sheets/673c92b4c52264bcb973.png"
    assert expected_hash == (
        "29483bd60135898edee85fbe8f31c56fca3d3e77c7655de95fabf25cc2eaa630"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\任务\\006死亡.Img"
    assert layer["image_digest"] == (
        "c494b6748c458dad0b57a0322b875ad5612906f7f34adb2cf812d21aeca9fab6"
    )
    assert layer["frame_count"] == 80
    assert layer["frames_per_direction"] == 10


def test_task007_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/假虞定国.chr",
        "/char/任务/无赖肥五.chr",
        "/char/任务/王二麻子.chr",
        "/Char/任务/郭督军.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task007-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.TASK007_TEMPLATE == "npc-template/npc-list/王二麻子"
    assert module.TASK007_NAME == "王二麻子"
    assert relative == "enemies/sheets/b26cdfa4c2788723819a.png"
    assert expected_hash == (
        "3f06395b584e5c5b4994f077c1a3daf5dd0b84102f4113de6ee7f5e67cf31e3d"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\007攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "0abc810e2f1127867294da708f98a35c99dab378183b7440099255b208fae0ed"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_task007_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/假虞定国.chr",
        "/char/任务/无赖肥五.chr",
        "/char/任务/王二麻子.chr",
        "/Char/任务/郭督军.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task007-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/68a451eaa5d671046e76.png"
    assert expected_hash == (
        "fe37f1ad30f55317555e530abb10598472be82be8918f62b7460094debfdcf88"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\007站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "c9384f9b2fb542ca91d55066a89ec675360c16bfaea04617b7d4a5feb17fd5d0"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_task007_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/假虞定国.chr",
        "/char/任务/无赖肥五.chr",
        "/char/任务/王二麻子.chr",
        "/Char/任务/郭督军.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task007-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/f4e5ed177309f5974f45.png"
    assert expected_hash == (
        "46c252711882e3b5cae8e8a1555dffbd3ec7253094715b19ab8056da7599dac7"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\007行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "b9c900f699291a316b766566d823e9fde98b9fc4f462a8411ddfea1945ff8187"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_task007_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/假虞定国.chr",
        "/char/任务/无赖肥五.chr",
        "/char/任务/王二麻子.chr",
        "/Char/任务/郭督军.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["task007-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/bca6a7831f904a71b678.png"
    assert expected_hash == (
        "9f603293f113a3c631d82ffc4936e15bcac31856663d0a73038b147f19ac1fcd"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\任务\\007死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "339a205b00dbe45fe8431a95c20f49898ec9ebe7d78feee095e00005cf3816d2"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_animal005_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/动物/005.chr",
        "/char/地图/华东/杭州城/野兔.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal005-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.ANIMAL005_TEMPLATE == "npc-template/npc-list/野兔"
    assert module.ANIMAL005_NAME == "野兔"
    assert relative == "enemies/sheets/736458ace93837dd4e84.png"
    assert expected_hash == (
        "d45c1264d3523e6ed2423e77dfb60afe32dacdaa146987e9e213316ebe2e842e"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\005攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "3c7551d46d827087261775630e251c7c92eee417a12b6b51b9a1ecadcf7c14b2"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_animal005_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/动物/005.chr",
        "/char/地图/华东/杭州城/野兔.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal005-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/ab3619f5f28d87568a79.png"
    assert expected_hash == (
        "7d5cd26796c641ea262f7c97a7b14f4a7f9b0e7fd78ac465995331353896787a"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\005站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "58c1c4b271d4370906a9a2d42bee03bdbda0fa37d749291c701b41e0c2f30a14"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_animal005_run_partial_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/动物/005.chr",
        "/char/地图/华东/杭州城/野兔.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal005-run-v2-with-original-directions"
    ]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/b9fafbf98cb45309481b.png"
    assert expected_hash == (
        "4643034cd143c6bb6f4fdf0d9e6db96575a9325de18b5f2f6e8968193892c271"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\005行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "67ceece1c4f3ae8324cbe8f8bbac2fd287c12356c2b2e37a7f548744e8728f05"
        for layer in layers
    )
    assert all(layer["frame_count"] == 40 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 5 for layer in layers)


def test_animal005_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/动物/005.chr",
        "/char/地图/华东/杭州城/野兔.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal005-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/8eabfcf6a57b89ac9f7d.png"
    assert expected_hash == (
        "b7bbc1d594c8607981c8ff9c2546ff47761ef46f3741e0931bfa9b2d6aa2b6f3"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\005死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "d748d925a72e6b59ebafa7d988caac3ea3e47f6998e540edaed173db667aa977"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_animal006_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/四角鹿.chr",
        "/char/任务/老驯鹿.chr",
        "/char/任务/驯鹿.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal006-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.ANIMAL006_TEMPLATE == "npc-template/npc-list/四角鹿"
    assert module.ANIMAL006_NAME == "四角鹿"
    assert relative == "enemies/sheets/38c6fc106e6983ca16d5.png"
    assert expected_hash == (
        "8f380d1a1cb3265a76f9f1ee92afc5e2395ed3fa9977102f1bfaf38d37d6b124"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\006攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "58c27dcf3f50f2ab8c4aac7502b7a446708c63c0fba9efa5191e725cd7928092"
        for layer in layers
    )
    assert all(layer["frame_count"] == 72 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 9 for layer in layers)


def test_animal008_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/斑纹虎.chr",
        "/char/任务/雄老虎.chr",
        "/Char/地图/华中/衡山/花斑虎.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal008-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.ANIMAL008_TEMPLATE == "npc-template/npc-list/斑纹虎"
    assert module.ANIMAL008_NAME == "斑纹虎"
    assert relative == "enemies/sheets/8afbe0dc8fdf844f1d7b.png"
    assert expected_hash == (
        "75d6575d5fdeb4637ecc839013a2170a818c670c5b74ace0e2bc60ad8cd0bf40"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\008攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "158fc25db422fce53fa92c911312fdb669d877bf11edb5d1a6504e7a056c5d1f"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_animal008_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/斑纹虎.chr",
        "/char/任务/雄老虎.chr",
        "/Char/地图/华中/衡山/花斑虎.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal008-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/0dff8c908e993b670813.png"
    assert expected_hash == (
        "5b4cd902d42bcc273a27655522fc25ffb26c24e234a3cb82a7d81464174a725b"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\008站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "90ee3d0d958150832b3c934f18397a52c84c038752dc3199d2f1633d0ea01c7c"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_animal008_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/斑纹虎.chr",
        "/char/任务/雄老虎.chr",
        "/Char/地图/华中/衡山/花斑虎.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal008-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/4b1e194aabb30719676e.png"
    assert expected_hash == (
        "ca4d68a7405604b9f4e42559865e945bf938165d1cb5b7bc168a34ac83b9fc7d"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\008死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "f65035fff20f6b5563d91f6972bd1b03f25b8fa6bab452df30f6f260749cce33"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_animal008_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/斑纹虎.chr",
        "/char/任务/雄老虎.chr",
        "/Char/地图/华中/衡山/花斑虎.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal008-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/219daec518c312c52bee.png"
    assert expected_hash == (
        "5098a64da68cb5e7bfd75bb8dc66da920ce0fdbf89872169957a0f574db7c9ee"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\008行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "bbf02b274743aaaa1b4d91929f7638ed8e99edbb79941620baa67b7ae5d92909"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_animal009_attack_v2_is_bound_to_its_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/桐柏山/花斑豹.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal009-attack-v2"]
    layer = manifest["visuals"][consumer]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL009_TEMPLATE == "npc-template/npc-list/花斑豹"
    assert module.ANIMAL009_NAME == "花斑豹"
    assert relative == "enemies/sheets/98101eba32a88c10deaa.png"
    assert expected_hash == (
        "ba2acbd7dd8d3061f467ace4d6fe8228a5abe086cc77dc2a9f13c2a153aa3b65"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\009攻击.Img"
    assert layer["image_digest"] == (
        "3a9e5cac3ec86ab10d6b06483fb7f455e586266d23ac1cd55c4bafb739591ec8"
    )
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10


def test_animal009_death_v2_is_bound_to_its_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/桐柏山/花斑豹.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal009-death-v2"]
    layer = manifest["visuals"][consumer]["actions"]["死亡"]

    # Assert
    assert module.ANIMAL009_TEMPLATE == "npc-template/npc-list/花斑豹"
    assert module.ANIMAL009_NAME == "花斑豹"
    assert relative == "enemies/sheets/519ce7ac2f187f8f244a.png"
    assert expected_hash == (
        "e7ef4ee2f0dd2d7adc06e7b45780994f3f344bfe096fbd569c5a91a0bdaf2b1c"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\009死亡.Img"
    assert layer["image_digest"] == (
        "67c73533d17b46a5c294754b1cbfe2ab2d8a70a3dda3da58fecb2422522bd8e2"
    )
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10


def test_animal009_stand_v2_is_bound_to_its_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/桐柏山/花斑豹.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal009-stand-v2"]
    layer = manifest["visuals"][consumer]["actions"]["站立"]

    # Assert
    assert module.ANIMAL009_TEMPLATE == "npc-template/npc-list/花斑豹"
    assert module.ANIMAL009_NAME == "花斑豹"
    assert relative == "enemies/sheets/f70cbce933843ba63ee8.png"
    assert expected_hash == (
        "6fdfacc7b445bd5e778b73e215f71e175c149bd33da1befe244d111457a6f467"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\009站立.Img"
    assert layer["image_digest"] == (
        "32cc401d2891b9203dbe14e4dec5e0074c0faf9e8d8e4c2ef4adc235051432cd"
    )
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_ms"] == 160


def test_animal009_run_v2_is_bound_to_its_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/桐柏山/花斑豹.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal009-run-v2"]
    layer = manifest["visuals"][consumer]["actions"]["跑步"]

    # Assert
    assert module.ANIMAL009_TEMPLATE == "npc-template/npc-list/花斑豹"
    assert module.ANIMAL009_NAME == "花斑豹"
    assert relative == "enemies/sheets/ca93fc0870e63477bebe.png"
    assert expected_hash == (
        "60e6ec82916901db7fbb1cf02298054aea9d8d69367d6e90279c1e1649fe9527"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\009行走.Img"
    assert layer["image_digest"] == (
        "52c7f8be110081829ed7bf5c5c7c9c143a7e66c722f0f6ebadde3efcce4b44d2"
    )
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_ms"] == 80


def test_animal010_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/灰猛熊.chr",
        "/Char/地图/华中/巫山/灰熊.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal010-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.ANIMAL010_TEMPLATE == "npc-template/npc-list/灰熊"
    assert module.ANIMAL010_NAME == "灰熊"
    assert relative == "enemies/sheets/eeb33f5cab996486a2ee.png"
    assert expected_hash == (
        "c3edb181fd56203b142ea1470cc4baeaab0161a248123ddf6d6396cfa25b410e"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\010攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "553a6c9c655d36021d8932b35abb93602cbfbe8d42e93c54f41745452586a955"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal010_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/灰猛熊.chr",
        "/Char/地图/华中/巫山/灰熊.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal010-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert module.ANIMAL010_TEMPLATE == "npc-template/npc-list/灰熊"
    assert module.ANIMAL010_NAME == "灰熊"
    assert relative == "enemies/sheets/0a0d16f1cc5e344f602c.png"
    assert expected_hash == (
        "837c8a0aac7bb27d971709720e21a555cb35af40b6c48aaf3e7dda1945566b4f"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\010站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "3faa3c191b1e3f62135daf44756b574f6aa6eb33b6013eb761fef7b3056fb570"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_ms"] == 160 for layer in layers)


def test_animal010_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/灰猛熊.chr",
        "/Char/地图/华中/巫山/灰熊.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal010-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert module.ANIMAL010_TEMPLATE == "npc-template/npc-list/灰熊"
    assert module.ANIMAL010_NAME == "灰熊"
    assert relative == "enemies/sheets/22f70024ad03948847b0.png"
    assert expected_hash == (
        "204c80abfaf5cc437037cb06ada6af5922bb3b4319b923f5436e9ea7e1987ab5"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\010行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "9afca91ffebab0667b85c6f9c3f166b5e20bd3991374a657823d2b60cc31fdc3"
        for layer in layers
    )
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal010_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/灰猛熊.chr",
        "/Char/地图/华中/巫山/灰熊.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal010-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert module.ANIMAL010_TEMPLATE == "npc-template/npc-list/灰熊"
    assert module.ANIMAL010_NAME == "灰熊"
    assert relative == "enemies/sheets/aa85b98b4665f0d7c4fe.png"
    assert expected_hash == (
        "9525d31177efeb5f93ee5b2f4a695f8ce1d5c833cadc3bbb3f4ae634e2951cd8"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\010死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "82cd725c512bb40e0e61f60fe21851f970bd30b5d357e279f6d557987a71cc9a"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal011_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/野猴子.chr",
        "/Char/任务/魔猴崽.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal011-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.ANIMAL011_TEMPLATE == "npc-template/npc-list/野猴子"
    assert module.ANIMAL011_NAME == "野猴子"
    assert relative == "enemies/sheets/517c7f7e13c54fcd67d5.png"
    assert expected_hash == (
        "a79963656fb4a76ff48ab0697c04bf283244a286ae06263720f6063440203ad3"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\011攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "f18f30e25da8c15813f57a0217cdd18ac7e9ce2a9670e230dc51e4b64fb92aa9"
        for layer in layers
    )
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["frame_count"] == 88 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 11 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal011_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/野猴子.chr",
        "/Char/任务/魔猴崽.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal011-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert module.ANIMAL011_TEMPLATE == "npc-template/npc-list/野猴子"
    assert module.ANIMAL011_NAME == "野猴子"
    assert relative == "enemies/sheets/42cc0319474794bd2acb.png"
    assert expected_hash == (
        "a187e935a6c07869d2e47c976225ead85cb3633ec441ed3a90c5c6e14b6cb1e9"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\011死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "9aea7ae468e2729e78adf94e8c2acc7b4f0b2a9705f93f9c44c1c14e3463935c"
        for layer in layers
    )
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal011_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/野猴子.chr",
        "/Char/任务/魔猴崽.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal011-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert module.ANIMAL011_TEMPLATE == "npc-template/npc-list/野猴子"
    assert module.ANIMAL011_NAME == "野猴子"
    assert relative == "enemies/sheets/80768d1c0d74106bd4b2.png"
    assert expected_hash == (
        "61686384451cae83ec654d45e46c014e9c5a0940efa37133ad149ab4463ba8e0"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\011站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "4129011c84c846de4d2e93657345df038b6750a160db24585d8d5513bc2c7d8e"
        for layer in layers
    )
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_ms"] == 160 for layer in layers)


def test_animal011_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/野猴子.chr",
        "/Char/任务/魔猴崽.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal011-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert module.ANIMAL011_TEMPLATE == "npc-template/npc-list/野猴子"
    assert module.ANIMAL011_NAME == "野猴子"
    assert relative == "enemies/sheets/0aac4fa907e8781b0eb7.png"
    assert expected_hash == (
        "9e5cceb2c6ac256e0d87570bdbfb533d6817a98673c26972c8dbeb4499c48c21"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\011行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "9f1b12eea3c352ad7b023fa1a4331223b7d7ed7c8a38c658f0896262e1ab4cb2"
        for layer in layers
    )
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["frame_count"] == 88 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 11 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal012_attack_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/洞庭湖/绿皮鳄.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal012-attack-v2"]
    layer = manifest["visuals"][consumer]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL012_TEMPLATE == "npc-template/npc-list/绿皮鳄"
    assert module.ANIMAL012_NAME == "绿皮鳄"
    assert relative == "enemies/sheets/7e7f16896f7aab491d20.png"
    assert expected_hash == (
        "8f4998d2043cd202a99334b7ac0892994448a9b44c475596bba79930320161a9"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\012攻击.Img"
    assert layer["image_digest"] == (
        "529523b0d0ffc8f01787a14d7a9d8574200c4b999c70061c5db6b6a3a2797768"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 72
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 9
    assert layer["frame_ms"] == 80


def test_animal012_stand_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/洞庭湖/绿皮鳄.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal012-stand-v2"]
    layer = manifest["visuals"][consumer]["actions"]["站立"]

    # Assert
    assert module.ANIMAL012_TEMPLATE == "npc-template/npc-list/绿皮鳄"
    assert module.ANIMAL012_NAME == "绿皮鳄"
    assert relative == "enemies/sheets/8221fdf05c808a90854a.png"
    assert expected_hash == (
        "915aad031f21815d2627a1f55ec9990fbfd7172bb8cd9d6a9e5cb5a23893f491"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\012站立.Img"
    assert layer["image_digest"] == (
        "321fba12d0cd45396df6babe15f34277556a65306fc3f5f8985dfd245a47d525"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_ms"] == 160


def test_animal012_run_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/洞庭湖/绿皮鳄.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal012-run-v2"]
    layer = manifest["visuals"][consumer]["actions"]["跑步"]

    # Assert
    assert module.ANIMAL012_TEMPLATE == "npc-template/npc-list/绿皮鳄"
    assert module.ANIMAL012_NAME == "绿皮鳄"
    assert relative == "enemies/sheets/40842006af33be3a4ef8.png"
    assert expected_hash == (
        "e12fd8470cc2001c9660f5cd54f243a1ba6fa41cc16f8d01dfd6763a13c13a8a"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\012行走.Img"
    assert layer["image_digest"] == (
        "1ba160dc45eecd84bfe5b8a71a5bedd841e2c9e40fab8d39e8211f59fe13e88b"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_ms"] == 80


def test_animal012_death_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/洞庭湖/绿皮鳄.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal012-death-v2"]
    layer = manifest["visuals"][consumer]["actions"]["死亡"]

    # Assert
    assert module.ANIMAL012_TEMPLATE == "npc-template/npc-list/绿皮鳄"
    assert module.ANIMAL012_NAME == "绿皮鳄"
    assert relative == "enemies/sheets/799d9dd82420143cc990.png"
    assert expected_hash == (
        "e040209aec41895aac63f538c7f1b7b27de3b23d8b685a901e379ac0c18609ec"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\012死亡.Img"
    assert layer["image_digest"] == (
        "a575a02b075a969aee5799bf5d8f28dc13e13703d35fb2aac0ea57f471e2c7a1"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_ms"] == 80


def test_animal013_stand_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/洞庭湖/河马.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal013-stand-v2"]
    layer = manifest["visuals"][consumer]["actions"]["站立"]

    # Assert
    assert module.ANIMAL013_TEMPLATE == "npc-template/npc-list/河马"
    assert module.ANIMAL013_NAME == "河马"
    assert relative == "enemies/sheets/459a8ba546b96b65543e.png"
    assert expected_hash == (
        "a3c3309f0b07acfc3e72b6d8863d305f1bc78f729212537e0cd9852b83612232"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\013站立.Img"
    assert layer["image_digest"] == (
        "2a0053bb075fe09d5e0e0f54777d1ba96975e6d8e7b9aa236435d0b0937acd95"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_ms"] == 160


def test_animal013_run_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/洞庭湖/河马.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal013-run-v2"]
    layer = manifest["visuals"][consumer]["actions"]["跑步"]

    # Assert
    assert module.ANIMAL013_TEMPLATE == "npc-template/npc-list/河马"
    assert module.ANIMAL013_NAME == "河马"
    assert relative == "enemies/sheets/872f39d8a625408d8306.png"
    assert expected_hash == (
        "de0506967707a3fbc84148152da8c12636a411b44e54d0db30b2d736168fc257"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\013行走.Img"
    assert layer["image_digest"] == (
        "3d6e0815ef2be421b8afd3d7f4a0a923562a2d6e8e5db57c8f6044f6ff9e84ce"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 40
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 5
    assert layer["frame_ms"] == 80


def test_animal015_attack_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/江陵府/野象.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal015-attack-v2"]
    layer = manifest["visuals"][consumer]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL015_TEMPLATE == "npc-template/npc-list/野象"
    assert module.ANIMAL015_NAME == "野象"
    assert relative == "enemies/sheets/859c0b91ba83ce4fff53.png"
    assert expected_hash == (
        "e14d61cc7ccbc51105a650bb7c76fb95ae7388372ee303f6be3a5694062a1eaf"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\015攻击.Img"
    assert layer["image_digest"] == (
        "bbdd61ce64ff8b5fd97e5ef2609fb7b76479a587ce9fae8623264474b7146b3f"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_ms"] == 80


def test_animal016_attack_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/花雨洞/水蓝妖蛛.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal016-attack-v2"]
    layer = manifest["visuals"][consumer]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL016_TEMPLATE == "npc-template/npc-list/水蓝妖蛛"
    assert module.ANIMAL016_NAME == "水蓝妖蛛"
    assert relative == "enemies/sheets/ca72cb5e929743b2b980.png"
    assert expected_hash == (
        "2d91e3c46722277ef1d9f5f726c058a00bb586dd5b1056eecdf8aac2414fbc17"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\016攻击.Img"
    assert layer["image_digest"] == (
        "5a5ed64d9fea21e7ebaa5a4134c28091bfa0b88a2ad2a1fdb6fb0aa0e75ddb63"
    )
    assert layer["frame_width"] == 640
    assert layer["frame_height"] == 480
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 321
    assert layer["center_y"] == 249
    assert layer["frame_ms"] == 80


def test_animal016_run_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/花雨洞/水蓝妖蛛.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal016-run-v2-with-original-directions"
    ]
    layer = manifest["visuals"][consumer]["actions"]["跑步"]

    # Assert
    assert module.ANIMAL016_TEMPLATE == "npc-template/npc-list/水蓝妖蛛"
    assert module.ANIMAL016_NAME == "水蓝妖蛛"
    assert relative == "enemies/sheets/f1c6696dd71c94e2ea2b.png"
    assert expected_hash == (
        "10941cdeff2c4a16cf36d04f2689e143fe34a0358de3175540d862ee86f72b9d"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\016行走.Img"
    assert layer["image_digest"] == (
        "999ec01c14f087b4021f96b5cbf8432457cbc7edcb1878d3d58df3f689d42296"
    )
    assert layer["frame_width"] == 640
    assert layer["frame_height"] == 480
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 321
    assert layer["center_y"] == 249
    assert layer["frame_ms"] == 80


def test_animal016_stand_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/花雨洞/水蓝妖蛛.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal016-stand-v2-with-original-direction"
    ]
    layer = manifest["visuals"][consumer]["actions"]["站立"]

    # Assert
    assert module.ANIMAL016_TEMPLATE == "npc-template/npc-list/水蓝妖蛛"
    assert module.ANIMAL016_NAME == "水蓝妖蛛"
    assert relative == "enemies/sheets/0c25c6cf6084b5f8a1ff.png"
    assert expected_hash == (
        "aa3a0cb0a0c290742f8df5a2f4907de6442c1e90f19fb79d31f251481bf6cba2"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\016站立.Img"
    assert layer["image_digest"] == (
        "1cd425ece0f52b7c487eebb0bc950f3204db4dfdda562255ac9fee8b7f7398ed"
    )
    assert layer["frame_width"] == 640
    assert layer["frame_height"] == 480
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 321
    assert layer["center_y"] == 249
    assert layer["frame_ms"] == 160


def test_animal016_death_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/花雨洞/水蓝妖蛛.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal016-death-v2-with-original-directions"
    ]
    layer = manifest["visuals"][consumer]["actions"]["死亡"]

    # Assert
    assert module.ANIMAL016_TEMPLATE == "npc-template/npc-list/水蓝妖蛛"
    assert module.ANIMAL016_NAME == "水蓝妖蛛"
    assert relative == "enemies/sheets/21869c1dc8695193a477.png"
    assert expected_hash == (
        "8d9e2294b2577bfe449ac3f8b3184cbbacf8d19a7be865db5be7533322e1e2a0"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\016死亡.Img"
    assert layer["image_digest"] == (
        "70e4792fc230a1384df5841d09ab8ef851ee66705ebcb2cbce2613580a786f04"
    )
    assert layer["frame_width"] == 640
    assert layer["frame_height"] == 480
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 321
    assert layer["center_y"] == 249
    assert layer["frame_ms"] == 80


def test_animal017_attack_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/花雨洞/多目狼蛛.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal017-attack-v2"]
    layer = manifest["visuals"][consumer]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL017_TEMPLATE == "npc-template/npc-list/多目狼蛛"
    assert module.ANIMAL017_NAME == "多目狼蛛"
    assert relative == "enemies/sheets/84759daf0bc65a5edd55.png"
    assert expected_hash == (
        "ffec9aa8131a173de1bb087e33da63670eab4e3da5d5b760caef7b4799f05b7b"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\017攻击.Img"
    assert layer["image_digest"] == (
        "a0da7c6650511941790144945a5670be5bd4ff64ee41da915feeb5d560eb78cd"
    )
    assert layer["frame_width"] == 640
    assert layer["frame_height"] == 480
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 329
    assert layer["center_y"] == 248
    assert layer["frame_ms"] == 80


def test_animal017_death_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/花雨洞/多目狼蛛.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal017-death-v2-with-original-directions"
    ]
    layer = manifest["visuals"][consumer]["actions"]["死亡"]

    # Assert
    assert module.ANIMAL017_TEMPLATE == "npc-template/npc-list/多目狼蛛"
    assert module.ANIMAL017_NAME == "多目狼蛛"
    assert relative == "enemies/sheets/f7e2fd2ee94bc989eff7.png"
    assert expected_hash == (
        "800f3e93e2d9675d6e8c9f97c01694762c5cf6366c7d9f94ebd58c0827ced3c9"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\017死亡.Img"
    assert layer["image_digest"] == (
        "2cd7c485947069939bab1c2a015631a213dc602491fd64bcdea47992c9a20600"
    )
    assert layer["frame_width"] == 640
    assert layer["frame_height"] == 480
    assert layer["frame_count"] == 56
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 7
    assert layer["center_x"] == 329
    assert layer["center_y"] == 248
    assert layer["frame_ms"] == 80


def test_animal017_stand_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/花雨洞/多目狼蛛.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal017-stand-v2-with-original-direction"
    ]
    layer = manifest["visuals"][consumer]["actions"]["站立"]

    # Assert
    assert module.ANIMAL017_TEMPLATE == "npc-template/npc-list/多目狼蛛"
    assert module.ANIMAL017_NAME == "多目狼蛛"
    assert relative == "enemies/sheets/769a8cc8222c1badba7e.png"
    assert expected_hash == (
        "72651f9a42cf71c0398d9afa0801912ccc0bf7dc6dc33a789f11634a011ddeae"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\017站立.Img"
    assert layer["image_digest"] == (
        "01550d0aa71c6e8cf2968fafaf95d5f5fe429e242e827f9649edaf4655229f47"
    )
    assert layer["frame_width"] == 640
    assert layer["frame_height"] == 480
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 329
    assert layer["center_y"] == 248
    assert layer["frame_ms"] == 160


def test_animal017_run_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/花雨洞/多目狼蛛.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal017-run-v2"]
    layer = manifest["visuals"][consumer]["actions"]["跑步"]

    # Assert
    assert module.ANIMAL017_TEMPLATE == "npc-template/npc-list/多目狼蛛"
    assert module.ANIMAL017_NAME == "多目狼蛛"
    assert relative == "enemies/sheets/a5d5f15afd089d1ffc3b.png"
    assert expected_hash == (
        "e9820a8cb53882cea0c9a4861b1bd872014e6a193b4dec498abb48ce71f1a50d"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\017行走.Img"
    assert layer["image_digest"] == (
        "b003172c9a2fd5ea0d0c3ca1af26071b03a4b1ba2e0ca3936289c48317b81be3"
    )
    assert layer["frame_width"] == 640
    assert layer["frame_height"] == 480
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 329
    assert layer["center_y"] == 248
    assert layer["frame_ms"] == 80


def test_animal018_attack_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/天台山/毒蜂王.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal018-attack-v2-with-original-direction"
    ]
    layer = manifest["visuals"][consumer]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL018_TEMPLATE == "npc-template/npc-list/毒蜂王"
    assert module.ANIMAL018_NAME == "毒蜂王"
    assert relative == "enemies/sheets/dd8d8ba9c6ce98fbffd2.png"
    assert expected_hash == (
        "842587130bf33c455dd07072e968b07dfb77de090d3b0862eb04776a2d128a99"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\018攻击.Img"
    assert layer["image_digest"] == (
        "183c607cc9916254ce36d75938ef76f513b3033dd4a6594f5274bcb66456f854"
    )
    assert layer["frame_width"] == 640
    assert layer["frame_height"] == 480
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 319
    assert layer["center_y"] == 290
    assert layer["frame_ms"] == 80


def test_animal018_stand_v2_is_bound_to_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/天台山/毒蜂王.chr",
        "/char/地图/华东/天台山/狩猎毒蜂王.chr",
        "/Char/地图/华中/江陵府/毒蜂精.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal018-stand-v2"]
    layers = [
        manifest["visuals"][consumer]["actions"]["站立"] for consumer in consumers
    ]

    # Assert
    assert relative == "enemies/sheets/9b3ee52e0f4193850478.png"
    assert expected_hash == (
        "9ccd2b9fa3b3cd017f00d75b005d397700435cf86322b0789b26a95f3a21563f"
    )
    assert all(layer == layers[0] for layer in layers)
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\018站立.Img"
    assert layer["image_digest"] == (
        "5e5d180d1e3cd6acda7020e61b4109ef736052d2bf0aec80702cdba9a220143f"
    )
    assert layer["frame_width"] == 640
    assert layer["frame_height"] == 480
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 319
    assert layer["center_y"] == 289
    assert layer["frame_ms"] == 160


def test_animal019_attack_partial_v2_is_bound_to_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/野山羊.chr",
        "/char/地图/华东/天台山/疯羊.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal019-attack-v2-with-original-directions"
    ]
    layers = [
        manifest["visuals"][consumer]["actions"]["攻击"] for consumer in consumers
    ]

    # Assert
    assert module.ANIMAL019_TEMPLATE == "npc-template/npc-list/野山羊"
    assert module.ANIMAL019_NAME == "野山羊"
    assert relative == "enemies/sheets/5cc2904cb4d1c60180e3.png"
    assert expected_hash == (
        "84c56edcec42ec66dc6035d885c27f3791aa75715526d717ecc13e40040c4999"
    )
    assert all(layer == layers[0] for layer in layers)
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\019攻击.Img"
    assert layer["image_digest"] == (
        "b312aa663f8562efc2a121975fe0cadd21e26db0f3d2c8a4b90099509e201e76"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 159
    assert layer["center_y"] == 158
    assert layer["frame_ms"] == 80


def test_animal019_death_v2_is_bound_to_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/野山羊.chr",
        "/char/地图/华东/天台山/疯羊.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal019-death-v2"]
    layers = [
        manifest["visuals"][consumer]["actions"]["死亡"] for consumer in consumers
    ]

    # Assert
    assert module.ANIMAL019_TEMPLATE == "npc-template/npc-list/野山羊"
    assert module.ANIMAL019_NAME == "野山羊"
    assert relative == "enemies/sheets/e37c7c45de5aff776230.png"
    assert expected_hash == (
        "75e44a7cab42e0dd654d15e3b258c7a6f6c77f9228b5dfba1b7b4df1184aabf2"
    )
    assert all(layer == layers[0] for layer in layers)
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\019死亡.Img"
    assert layer["image_digest"] == (
        "71730984712fefeb2b026357e865631b24de496ac6eefa4bf2c81eedc2a8d4ba"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 159
    assert layer["center_y"] == 158
    assert layer["frame_ms"] == 80


def test_animal019_stand_partial_v2_is_bound_to_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/野山羊.chr",
        "/char/地图/华东/天台山/疯羊.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal019-stand-v2-with-original-direction"
    ]
    layers = [
        manifest["visuals"][consumer]["actions"]["站立"] for consumer in consumers
    ]

    # Assert
    assert module.ANIMAL019_TEMPLATE == "npc-template/npc-list/野山羊"
    assert module.ANIMAL019_NAME == "野山羊"
    assert relative == "enemies/sheets/33340b12c4428172a9f8.png"
    assert expected_hash == (
        "c1535d1a75e36f1e8ec4b6040457278f3bc648a48ec20eb5474dbf5e657a6201"
    )
    assert all(layer == layers[0] for layer in layers)
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\019站立.Img"
    assert layer["image_digest"] == (
        "3a8eb34c43926fb2fceaae35b79913a4fc98178876479ed28e1a14706c3ff47d"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 159
    assert layer["center_y"] == 158
    assert layer["frame_ms"] == 160


def test_animal019_run_v2_is_bound_to_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/野山羊.chr",
        "/char/地图/华东/天台山/疯羊.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal019-run-v2"]
    layers = [
        manifest["visuals"][consumer]["actions"]["跑步"] for consumer in consumers
    ]

    # Assert
    assert module.ANIMAL019_TEMPLATE == "npc-template/npc-list/野山羊"
    assert module.ANIMAL019_NAME == "野山羊"
    assert relative == "enemies/sheets/2d02aa48e4df4e987680.png"
    assert expected_hash == (
        "b9efb4276994b94b0b71be8c80d7fc348db7028aea1b4f760f2c7a91313acadc"
    )
    assert all(layer == layers[0] for layer in layers)
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\019行走.Img"
    assert layer["image_digest"] == (
        "7b5483e64356db4df208c1e79973c0679d5d3f99aa65646a138f02d5671e0be7"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 159
    assert layer["center_y"] == 158
    assert layer["frame_ms"] == 80


def test_animal019_reengagement_moves_off_the_original_hangzhou_wall():
    # Arrange: the failed matrix left the player at (16032, 6768), the pet at
    # (16160, 6768), and the first +384 X goat across blocked source cells.
    module = load_module()
    obstacle_root = Path(__file__).parents[2] / "data/maps"
    cells = (obstacle_root / "obstacles/67aa247b.obs").read_bytes()
    player = {"confirmed": [16032, 6768]}
    entities = [
        {"id": "entity/pet/test", "name": "雪刃虎", "screen_x": 128, "screen_y": 0},
        {
            "id": module.NPC001_TARGET_ID,
            "name": module.ANIMAL019_NAME,
            "screen_x": 384,
            "screen_y": 0,
        },
    ]

    # Act: select a real-click corridor against the client/server-matching
    # original .obs, not against a visual guess or a fresh navigation request.
    lane = module.source_open_fox_lane(player, entities, "杭州城")

    # Assert: the old pet-to-goat row contains a solid wall, while both the
    # player click and the fresh +384 X preview lane are source-passable.
    blocked_col, blocked_row = 253, 6768 // 32
    blocked_offset = 2 * (blocked_row * 440 + blocked_col)
    assert cells[blocked_offset : blocked_offset + 2] == b"\xff\xff"
    assert lane["source_sha256"] == (
        "06df0ae808a64b104bc7d3b4386640378064c7ad250d7c9283dcafa7a4317745"
    )
    assert lane["origin"] == [16032, 6768]
    assert lane["destination"] == [15968, 6640]
    assert lane["player_segment_passable"] is True
    assert lane["fox_lane_passable"] is True


def test_animal019_attack_e2e_requires_confirmed_arrival_and_fresh_natural_run():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('report["animal019_run_sheet"] = animal019_run_sheet')
    end = source.index('report["animal019_attack_consumer"]', start)
    flow = source[start:end]

    # Act
    lane = flow.index("source_open_fox_lane(")
    click = flow.index("animal019_ground = click_clear_ground(")
    arrival = flow.index('report["animal019_confirmed_arrival"]')
    second_run = flow.index('report["animal019_reengaged_run_consumer"]')
    target_band = flow.index('report["animal019_reengaged"]')

    # Assert: a witnessed ground click alone is insufficient. The player
    # must reach the lane before one fresh server-owned preview starts, then
    # its own second Run must precede the unchanged strict attack assertion.
    assert lane < click < arrival < second_run < target_band
    assert 'animal019_ground["fresh_navigation"]' in flow
    assert '"witnessed_click"' in flow
    assert "moved>=32**2&&remaining<=32**2" in flow
    assert 'initial_command="previewpetcombat " + ANIMAL019_TEMPLATE' in flow
    assert "t.render_intent?.action==='跑步'" in flow
    assert 'expected_sheet_id("animal019-run-v2")' in flow
    assert 'animal019_reengaged["goat"]["world_x"]' in flow
    assert "< 400" in flow and "< 200" in flow
    attack = source[end : source.index('report["animal019_attack_sheet"]', end)]
    assert "t.render_intent?.action==='攻击'" in attack
    assert 'expected_sheet_id("animal019-attack-v2-with-original-directions")' in attack


def test_animal021_attack_partial_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/七星洞/飞天蝙蝠.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal021-attack-v2-with-original-directions"
    ]
    layer = manifest["visuals"][consumer]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL021_TEMPLATE == "npc-template/npc-list/飞天蝙蝠"
    assert module.ANIMAL021_NAME == "飞天蝙蝠"
    assert relative == "enemies/sheets/5f80e15219ffca3535f9.png"
    assert expected_hash == (
        "a8af462d090bd5f2ec0c1e083d43e3820e96ca6939c1a69d2ef48e094d500114"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\021攻击.Img"
    assert layer["image_digest"] == (
        "87df6a1f5211b9613222b05e7d23ee5674370a81fdd923104f3052b924b4afb9"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 56
    assert layer["source_frame_count"] == 56
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 7
    assert layer["center_x"] == 158
    assert layer["center_y"] == 136
    assert layer["frame_ms"] == 80


def test_animal021_stand_partial_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/七星洞/飞天蝙蝠.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal021-stand-v2-with-original-directions"
    ]
    layer = manifest["visuals"][consumer]["actions"]["站立"]

    # Assert
    assert module.ANIMAL021_TEMPLATE == "npc-template/npc-list/飞天蝙蝠"
    assert module.ANIMAL021_NAME == "飞天蝙蝠"
    assert relative == "enemies/sheets/221aa3b0762c2cd20e85.png"
    assert expected_hash == (
        "d90c53befa7764d34b6e24209a3b449de7a03a0d42f78b904f9e9cb1fca8dbbb"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\021站立.Img"
    assert layer["image_digest"] == (
        "51a90d932745d67045f671a6e876d23ae65277f752f48bf8229d45fb659194c3"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 96
    assert layer["source_frame_count"] == 96
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 12
    assert layer["center_x"] == 158
    assert layer["center_y"] == 136
    assert layer["frame_ms"] == 160


def test_animal021_death_partial_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/七星洞/飞天蝙蝠.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal021-death-v2-with-original-directions"
    ]
    layer = manifest["visuals"][consumer]["actions"]["死亡"]

    # Assert
    assert module.ANIMAL021_TEMPLATE == "npc-template/npc-list/飞天蝙蝠"
    assert module.ANIMAL021_NAME == "飞天蝙蝠"
    assert relative == "enemies/sheets/f9e16b1725ae05e2146b.png"
    assert expected_hash == (
        "9fae256cee542c9dade50be857ac1a22cb1ff17731aae1e77195597bdd568d1c"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\021死亡.Img"
    assert layer["image_digest"] == (
        "db161d9ed130d1fab2aa7acc42b80376f61c652a9e7e8c524453bbe8cb48d735"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 56
    assert layer["source_frame_count"] == 56
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 7
    assert layer["center_x"] == 158
    assert layer["center_y"] == 136
    assert layer["frame_ms"] == 80


def test_animal022_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/蟾蜍妖.chr",
        "/Char/动物/022.chr",
        "/char/地图/华东/太湖/癞蛤蟆.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal022-attack-v2"]
    layers = [
        manifest["visuals"][consumer]["actions"]["攻击"] for consumer in consumers
    ]

    # Assert
    assert module.ANIMAL022_TEMPLATE == "npc-template/npc-list/蟾蜍妖"
    assert module.ANIMAL022_NAME == "蟾蜍妖"
    assert relative == "enemies/sheets/3ce183ce0af1b595eef0.png"
    assert expected_hash == (
        "33f80a97210afca04a6255cc220ea1b189f437e06a6e02002775ab05e6c34878"
    )
    assert all(layer == layers[0] for layer in layers)
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\022攻击.Img"
    assert layer["image_digest"] == (
        "6503044f4e8ab4cb1d23d2b85e938838d4fd61f40c9045cb9638de722452c4dc"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 119
    assert layer["center_y"] == 93
    assert layer["frame_ms"] == 80


def test_animal022_run_partial_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/蟾蜍妖.chr",
        "/Char/动物/022.chr",
        "/char/地图/华东/太湖/癞蛤蟆.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal022-run-v2-with-original-directions"
    ]
    layers = [
        manifest["visuals"][consumer]["actions"]["跑步"] for consumer in consumers
    ]

    # Assert
    assert module.ANIMAL022_TEMPLATE == "npc-template/npc-list/蟾蜍妖"
    assert module.ANIMAL022_NAME == "蟾蜍妖"
    assert relative == "enemies/sheets/c2b91d9266555578aac7.png"
    assert expected_hash == (
        "49afda01dfb5276753fe0c74bb9033dd6a3d04626fc0f352bcfce52d0c2c8217"
    )
    assert all(layer == layers[0] for layer in layers)
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\022行走.Img"
    assert layer["image_digest"] == (
        "eb1ebee15141209c63128a0de94d87fb1861969806ded20a09b1bf0e61a2c112"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 48
    assert layer["source_frame_count"] == 48
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 6
    assert layer["center_x"] == 119
    assert layer["center_y"] == 93
    assert layer["frame_ms"] == 80


def test_animal022_stand_partial_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/蟾蜍妖.chr",
        "/Char/动物/022.chr",
        "/char/地图/华东/太湖/癞蛤蟆.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal022-stand-v2-with-original-directions"
    ]
    layers = [
        manifest["visuals"][consumer]["actions"]["站立"] for consumer in consumers
    ]

    # Assert
    assert module.ANIMAL022_TEMPLATE == "npc-template/npc-list/蟾蜍妖"
    assert module.ANIMAL022_NAME == "蟾蜍妖"
    assert relative == "enemies/sheets/10a1ac91721d17aac8ee.png"
    assert expected_hash == (
        "d150f2ab4ebd437897b527f496f881336fe7512cf2b0cdadd4cd30069f66e37f"
    )
    assert all(layer == layers[0] for layer in layers)
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\022站立.Img"
    assert layer["image_digest"] == (
        "d8de326c2108a28b4cbf3abd001651972a223dc98222883285768ed1afbfdb1e"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 119
    assert layer["center_y"] == 93
    assert layer["frame_ms"] == 160


def test_animal022_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/蟾蜍妖.chr",
        "/Char/动物/022.chr",
        "/char/地图/华东/太湖/癞蛤蟆.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal022-death-v2"]
    layers = [
        manifest["visuals"][consumer]["actions"]["死亡"] for consumer in consumers
    ]

    # Assert
    assert module.ANIMAL022_TEMPLATE == "npc-template/npc-list/蟾蜍妖"
    assert module.ANIMAL022_NAME == "蟾蜍妖"
    assert relative == "enemies/sheets/9bba2fa20f48676a0592.png"
    assert expected_hash == (
        "062464eb3e10b55521489146d82883e58dd52a4ff821a338c7559ac3a4cf6536"
    )
    assert all(layer == layers[0] for layer in layers)
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\022死亡.Img"
    assert layer["image_digest"] == (
        "91d4cf50db428f05e5a38ccd0f29ca59bd3e2ebf6815f02800366a29fb21231b"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 119
    assert layer["center_y"] == 93
    assert layer["frame_ms"] == 80


def test_animal024_attack_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/雁荡山/狐狸.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal024-attack-v2"]
    layer = manifest["visuals"][consumer]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL024_TEMPLATE == "npc-template/npc-list/狐狸"
    assert module.ANIMAL024_NAME == "狐狸"
    assert relative == "enemies/sheets/70c7f95f503ace7bf286.png"
    assert expected_hash == (
        "994b9b05dbc26c65ee3485fd7248abd43617c60943fb76aac2afa328242a04ea"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\024攻击.Img"
    assert layer["image_digest"] == (
        "9c563e9121b38f18c4819af882ab67ce9ac3409f79aee68c5119ba21f4ed9e93"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 88
    assert layer["source_frame_count"] == 88
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 11
    assert layer["center_x"] == 120
    assert layer["center_y"] == 108
    assert layer["frame_ms"] == 80


def test_animal024_stand_partial_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/雁荡山/狐狸.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal024-stand-v2-with-original-directions"
    ]
    layer = manifest["visuals"][consumer]["actions"]["站立"]

    # Assert
    assert module.ANIMAL024_TEMPLATE == "npc-template/npc-list/狐狸"
    assert module.ANIMAL024_NAME == "狐狸"
    assert relative == "enemies/sheets/cc5bb9f0f2297711db25.png"
    assert expected_hash == (
        "a059d9eed3a275cc48ef451ebeb27ce01555d5b094d00e52fade153aad6a68c3"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\024站立.Img"
    assert layer["image_digest"] == (
        "8774ba520d1eea5364639c45b0c7b02ac2f4f85cb272de3a45c85aa27332f9c3"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 72
    assert layer["source_frame_count"] == 72
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 9
    assert layer["center_x"] == 120
    assert layer["center_y"] == 108
    assert layer["frame_ms"] == 160


def test_animal024_run_partial_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/雁荡山/狐狸.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal024-run-v2-with-original-directions"
    ]
    layer = manifest["visuals"][consumer]["actions"]["跑步"]

    # Assert
    assert module.ANIMAL024_TEMPLATE == "npc-template/npc-list/狐狸"
    assert module.ANIMAL024_NAME == "狐狸"
    assert relative == "enemies/sheets/30ee5619da9ce0419606.png"
    assert expected_hash == (
        "b749d68e6370ceaf977344ca52f062d0ed80d12135965a1ac8fbf0617e51607c"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\024行走.Img"
    assert layer["image_digest"] == (
        "fdf3493fe01705292ad20216c3297b191cd2e3860e7b83425ae78440393b16e7"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 72
    assert layer["source_frame_count"] == 72
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 9
    assert layer["center_x"] == 120
    assert layer["center_y"] == 108
    assert layer["frame_ms"] == 80


def test_animal024_run_e2e_uses_fresh_pet_combat_fixture_before_natural_chase():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('report["animal024_stand_sheet"]')
    end = source.index('report["animal024_run_sheet"]', start)
    animal024_run_flow = source[start:end]

    # Act
    preview_index = animal024_run_flow.index(
        'json.dumps("previewpetcombat " + ANIMAL024_TEMPLATE)'
    )
    wait_index = animal024_run_flow.index('report["animal024_run_consumer"]')

    # Assert
    assert preview_index < wait_index
    assert "click_clear_ground(browser)" not in animal024_run_flow


@pytest.mark.parametrize(
    "origin",
    [(7136, 8144), (9248, 11824), (16032, 6768)],
)
def test_animal024_reposition_selects_real_source_open_lane(origin):
    # Arrange: these are the three independently observed matrix positions.
    module = load_module()
    player = {"confirmed": list(origin)}

    # Act: inspect the exact original client/server-matching Hangzhou .obs.
    lane = module.source_open_fox_lane(player, [], "杭州城")

    # Assert: both the clicked path and the next +384 preview corridor are
    # source-passable, not just geometrically close in the rendered scene.
    assert lane["source_sha256"] == (
        "06df0ae808a64b104bc7d3b4386640378064c7ad250d7c9283dcafa7a4317745"
    )
    assert lane["player_segment_passable"] is True
    assert lane["fox_lane_passable"] is True
    assert lane["destination"] == [
        origin[0] + lane["logical"][0] - 400,
        origin[1] + lane["logical"][1] - 300,
    ]
    assert (
        sum(
            (end - start) ** 2
            for end, start in zip(lane["destination"], origin, strict=True)
        )
        >= 64**2
    )
    if origin == (16032, 6768):
        assert lane["destination"] != [16096, 6768], (
            "eastward click stays beside the blocking wall",
            lane,
        )


def test_animal024_reposition_rejects_unproved_map():
    # Arrange
    module = load_module()

    # Act/Assert: no guessed collision map may pass the fox fixture.
    with pytest.raises(AssertionError):
        module.source_open_fox_lane({"confirmed": [16032, 6768]}, [], "未知地图")


def test_animal024_attack_e2e_requires_real_movement_and_second_natural_chase():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('report["animal024_run_sheet"] = animal024_run_sheet')
    end = source.index('report["animal024_attack_consumer"]', start)
    flow = source[start:end]

    # Act
    lane = flow.index("source_open_fox_lane(")
    click = flow.index("animal024_ground = click_clear_ground(")
    arrival = flow.index('report["animal024_confirmed_arrival"]')
    reset = flow.index('json.dumps("previewpetcombat " + ANIMAL024_TEMPLATE)')
    band = flow.index('report["animal024_reengaged"]')
    second_run = flow.index('report["animal024_reengaged_run_consumer"]')

    # Assert: a witnessed real click, authoritative movement, source target
    # band, and another server-owned Run all precede the natural attack wait.
    assert lane < click < arrival < reset < band < second_run
    assert 'animal024_ground["fresh_navigation"]' in flow
    assert 'animal024_ground["witnessed_click"]' in flow
    assert "moved>=32**2&&remaining<=32**2" in flow
    assert "Math.abs(t.world_x-pet.world_x)<400" in flow
    assert "Math.abs(t.world_y-pet.world_y)<200" in flow
    assert "t.render_intent?.action==='跑步'" in flow


def test_animal024_stand_fixture_waits_for_authoritative_player_settle():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('report["pet_restored_after_animal022_death"]')
    end = source.index('report["animal024_stand_consumer"]', start)
    fixture_flow = source[start:end]

    # Act
    settle_index = fixture_flow.index("p.path_waiting===false")
    preview_index = fixture_flow.index(
        'json.dumps("previewreward " + ANIMAL024_TEMPLATE)'
    )

    # Assert
    assert settle_index < preview_index
    assert "p.route_destination===null" in fixture_flow


def test_animal024_death_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/雁荡山/狐狸.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal024-death-v2"]
    layer = manifest["visuals"][consumer]["actions"]["死亡"]

    # Assert
    assert module.ANIMAL024_TEMPLATE == "npc-template/npc-list/狐狸"
    assert module.ANIMAL024_NAME == "狐狸"
    assert relative == "enemies/sheets/1484233601d9fd887fb8.png"
    assert expected_hash == (
        "ef84ad3b1f1ae222d7e7ed48024f06fd4136c99b2f0bacd9d8fdfca3ecceb2b4"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\024死亡.Img"
    assert layer["image_digest"] == (
        "384e4ef9da66430b7a868fbdcdf9dc575dc1f658de902f1044fd5a463af5a7c0"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 72
    assert layer["source_frame_count"] == 72
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 9
    assert layer["center_x"] == 120
    assert layer["center_y"] == 108
    assert layer["frame_ms"] == 80


def test_animal025_stand_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/雁荡山/土狼.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal025-stand-v2"]
    layer = manifest["visuals"][consumer]["actions"]["站立"]

    # Assert
    assert module.ANIMAL025_TEMPLATE == "npc-template/npc-list/土狼"
    assert module.ANIMAL025_NAME == "土狼"
    assert relative == "enemies/sheets/6303fb358e3fd3ad7769.png"
    assert expected_hash == (
        "a466205f5be5ab686f4ee5f7d5b1d3f2611c22491b11d82d7f08522b03c2d5c2"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\025站立.Img"
    assert layer["image_digest"] == (
        "2be9c9ce0046e602cdf3b3b98f67806e20f93d6a378949efac59aa7ad302dcb8"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 64
    assert layer["source_frame_count"] == 64
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 8
    assert layer["center_x"] == 120
    assert layer["center_y"] == 107
    assert layer["frame_ms"] == 160


def test_animal025_run_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/雁荡山/土狼.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal025-run-v2"]
    layer = manifest["visuals"][consumer]["actions"]["跑步"]

    # Assert
    assert module.ANIMAL025_TEMPLATE == "npc-template/npc-list/土狼"
    assert module.ANIMAL025_NAME == "土狼"
    assert relative == "enemies/sheets/3fa666c76fbca60e8338.png"
    assert expected_hash == (
        "343d5f5f839cf07ad9f302ec49fda9a5083eb4eeefeb24ad47a18e902b8eff82"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\025行走.Img"
    assert layer["image_digest"] == (
        "e0b902e1285a00a04e1196bc47e64f25022d6b451b415d85ae2b875f12f0f889"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 64
    assert layer["source_frame_count"] == 64
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 8
    assert layer["center_x"] == 120
    assert layer["center_y"] == 107
    assert layer["frame_ms"] == 80


def test_animal025_attack_partial_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/雁荡山/土狼.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal025-attack-v2-with-original-direction"
    ]
    layer = manifest["visuals"][consumer]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL025_TEMPLATE == "npc-template/npc-list/土狼"
    assert module.ANIMAL025_NAME == "土狼"
    assert relative == "enemies/sheets/d7b59533fbbcc2d6b7fa.png"
    assert expected_hash == (
        "42785d1ad48bc911c839ef00b8c4dd1e95d356c58c2fd16e8d2ef2510f90ad16"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\025攻击.Img"
    assert layer["image_digest"] == (
        "3bb379408828a2639be8a9fd3c4047a9b02690e80f46dd1c5862be6427489e16"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 120
    assert layer["center_y"] == 107
    assert layer["frame_ms"] == 80


def test_animal025_death_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/雁荡山/土狼.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal025-death-v2"]
    layer = manifest["visuals"][consumer]["actions"]["死亡"]

    # Assert
    assert module.ANIMAL025_TEMPLATE == "npc-template/npc-list/土狼"
    assert module.ANIMAL025_NAME == "土狼"
    assert relative == "enemies/sheets/416dfb807e71226729d6.png"
    assert expected_hash == (
        "c8f18b52b0ff68dcd2e67768f6b29018b944b65d65de834fc6a497d08153a817"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\025死亡.Img"
    assert layer["image_digest"] == (
        "6b940d839a642d7dbef418dc11fd1790e82eccfd54e376f2f8077c99347a9cf2"
    )
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 120
    assert layer["center_y"] == 107
    assert layer["frame_ms"] == 80


def test_animal026_attack_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/武当山/黑鹰.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal026-attack-v2"]
    layer = manifest["visuals"][consumer]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL026_TEMPLATE == "npc-template/npc-list/黑鹰"
    assert module.ANIMAL026_NAME == "黑鹰"
    assert relative == "enemies/sheets/f0cea57e3092f3964bc8.png"
    assert expected_hash == (
        "f88587f217b0f9dd9c2d628f4e666adb535776b4e87e2d2943b0ec079344761a"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\026攻击.Img"
    assert layer["image_digest"] == (
        "b0eeba6a2e1d3062a7b3ba24f5439582d5ffac95c6aeae5153f6e621d398b335"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 72
    assert layer["source_frame_count"] == 72
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 9
    assert layer["center_x"] == 161
    assert layer["center_y"] == 142
    assert layer["frame_ms"] == 80


def test_animal026_stand_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/武当山/黑鹰.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal026-stand-v2"]
    layer = manifest["visuals"][consumer]["actions"]["站立"]

    # Assert
    assert module.ANIMAL026_TEMPLATE == "npc-template/npc-list/黑鹰"
    assert module.ANIMAL026_NAME == "黑鹰"
    assert relative == "enemies/sheets/7dd04e15e967a3a5fd27.png"
    assert expected_hash == (
        "d1824d249d4ab55f4a01d4bf1fc8b1b84e7355d4ede55f968944956ee4d77d0a"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\026站立.Img"
    assert layer["image_digest"] == (
        "96013342006ba28d67be9dd8bda10679d647803f5c4905839dc0502b5baa78a3"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 161
    assert layer["center_y"] == 142
    assert layer["frame_ms"] == 160


def test_animal026_run_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/武当山/黑鹰.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal026-run-v2"]
    layer = manifest["visuals"][consumer]["actions"]["跑步"]

    # Assert
    assert module.ANIMAL026_TEMPLATE == "npc-template/npc-list/黑鹰"
    assert module.ANIMAL026_NAME == "黑鹰"
    assert relative == "enemies/sheets/7288389976b3886e3153.png"
    assert expected_hash == (
        "81b7fe4080277f8c640ee26bd837895f004e7e69394f9189ae368e332cca9b3e"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\026行走.Img"
    assert layer["image_digest"] == (
        "58396991058d0c97be88353dcb3d800cc007027d358ee088fbc3902879452251"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 40
    assert layer["source_frame_count"] == 40
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 5
    assert layer["center_x"] == 161
    assert layer["center_y"] == 142
    assert layer["frame_ms"] == 80


def test_animal026_run_e2e_observes_natural_run_before_approach_and_attack():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('report["animal026_run_consumer"]')
    end = source.index('report["animal026_attack_sheet"]', start)
    animal026_flow = source[start:end]

    # Act
    run_index = animal026_flow.index('report["animal026_run_consumer"]')
    approach_index = animal026_flow.index("animal026_ground = click_clear_ground")
    attack_index = animal026_flow.index('report["animal026_attack_consumer"]')

    # Assert
    assert run_index < approach_index < attack_index
    assert "t.render_intent?.action==='跑步'" in animal026_flow
    assert 'report["animal026_run_sheet"]' in animal026_flow


def test_animal026_death_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/武当山/黑鹰.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal026-death-v2"]
    layer = manifest["visuals"][consumer]["actions"]["死亡"]

    # Assert
    assert module.ANIMAL026_TEMPLATE == "npc-template/npc-list/黑鹰"
    assert module.ANIMAL026_NAME == "黑鹰"
    assert relative == "enemies/sheets/64a83bb0e89f89ab800e.png"
    assert expected_hash == (
        "17aeed644abfcedbd48667e25fd67751ff3f0a9a3464653d6206240872072201"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\026死亡.Img"
    assert layer["image_digest"] == (
        "115db89bdf5f464aec922866a40daa961640df52a02cb28fd80bca1faace9cff"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 72
    assert layer["source_frame_count"] == 72
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 9
    assert layer["center_x"] == 161
    assert layer["center_y"] == 142
    assert layer["frame_ms"] == 80


def test_animal018_run_partial_v2_is_bound_to_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/天台山/毒蜂王.chr",
        "/char/地图/华东/天台山/狩猎毒蜂王.chr",
        "/Char/地图/华中/江陵府/毒蜂精.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal018-run-v2-with-original-direction"
    ]
    layers = [
        manifest["visuals"][consumer]["actions"]["跑步"] for consumer in consumers
    ]

    # Assert
    assert module.ANIMAL018_TEMPLATE == "npc-template/npc-list/毒蜂王"
    assert module.ANIMAL018_NAME == "毒蜂王"
    assert relative == "enemies/sheets/4fc5160c7d3c2ef9e2e2.png"
    assert expected_hash == (
        "9865dbecf6bf36cf25ef5c6f27647431a03296d23cae6d4ba4f4771085bde9da"
    )
    assert all(layer == layers[0] for layer in layers)
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\018行走.Img"
    assert layer["image_digest"] == (
        "839b6c40443e9cdc5d7ad7aa941568c6dbc8110457f3aff5eb7f63d074a98b9b"
    )
    assert layer["frame_width"] == 640
    assert layer["frame_height"] == 480
    assert layer["frame_count"] == 88
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 11
    assert layer["center_x"] == 316
    assert layer["center_y"] == 289
    assert layer["frame_ms"] == 80


def test_animal018_death_v2_is_bound_to_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/天台山/毒蜂王.chr",
        "/char/地图/华东/天台山/狩猎毒蜂王.chr",
        "/Char/地图/华中/江陵府/毒蜂精.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal018-death-v2"]
    layers = [
        manifest["visuals"][consumer]["actions"]["死亡"] for consumer in consumers
    ]

    # Assert
    assert module.ANIMAL018_TEMPLATE == "npc-template/npc-list/毒蜂王"
    assert module.ANIMAL018_NAME == "毒蜂王"
    assert relative == "enemies/sheets/7465ca235b9569fb9437.png"
    assert expected_hash == (
        "ae2d2346d936b4c4d7ead879b82da0eb40cf386ae2df245ea31c2ae547a12640"
    )
    assert all(layer == layers[0] for layer in layers)
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\018死亡.Img"
    assert layer["image_digest"] == (
        "86ca05787cc1ee5988bff9230c5e7e4c4cbaabf08179f96e37b2017ba660036a"
    )
    assert layer["frame_width"] == 640
    assert layer["frame_height"] == 480
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["center_x"] == 317
    assert layer["center_y"] == 293
    assert layer["frame_ms"] == 80


def test_animal015_stand_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/江陵府/野象.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal015-stand-v2"]
    layer = manifest["visuals"][consumer]["actions"]["站立"]

    # Assert
    assert module.ANIMAL015_TEMPLATE == "npc-template/npc-list/野象"
    assert module.ANIMAL015_NAME == "野象"
    assert relative == "enemies/sheets/e496f511a0e97f19329d.png"
    assert expected_hash == (
        "a8c3acec53199b5e41badf637f68f8403d849a2ddcca0270cf4a5f49b70d5763"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\015站立.Img"
    assert layer["image_digest"] == (
        "ee350739b6f137bd0662fd05c6904b1d9afaf2001edc4408e24adec292d3ee95"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_ms"] == 160


def test_animal015_run_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/江陵府/野象.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal015-run-v2"]
    layer = manifest["visuals"][consumer]["actions"]["跑步"]

    # Assert
    assert module.ANIMAL015_TEMPLATE == "npc-template/npc-list/野象"
    assert module.ANIMAL015_NAME == "野象"
    assert relative == "enemies/sheets/31dc4bb64e1cfc68d00a.png"
    assert expected_hash == (
        "6413f2b3d5a36bac1a41f738b9725bde456c4b817609ff10032ac934e127feac"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\015行走.Img"
    assert layer["image_digest"] == (
        "0fa7d6c593093a851e9d867dd0820db9af300ed51fb312a22e20d5bbc0801f21"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_ms"] == 80


def test_animal015_death_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/Char/地图/华中/江陵府/野象.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal015-death-v2"]
    layer = manifest["visuals"][consumer]["actions"]["死亡"]

    # Assert
    assert relative == "enemies/sheets/ec045a582512962bcd83.png"
    assert expected_hash == (
        "9c321fbf20b844bb5aca67383a23ad94cb1feefb080f8b773e992c544fea9ba3"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\015死亡.Img"
    assert layer["image_digest"] == (
        "faef39651398932504ecd2d3d5cea6d8cc928f37f98a20be720e7711d38a1eab"
    )
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["frame_count"] == 80
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_ms"] == 80


def test_animal006_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/四角鹿.chr",
        "/char/任务/老驯鹿.chr",
        "/char/任务/驯鹿.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal006-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/7889e09ca222a23d06a3.png"
    assert expected_hash == (
        "f9f9b189fd57b9cfd1eb314bdc76f6efbc0301ad1ddbd2c52bd6ce35f8a4e222"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\006站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "09ae462bfdba7759352ebaf3d0de821109cce683b8c527cd7e666657c75add8d"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_animal006_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/四角鹿.chr",
        "/char/任务/老驯鹿.chr",
        "/char/任务/驯鹿.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal006-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/f0acf4f56fea7b0f5221.png"
    assert expected_hash == (
        "c2e745a8ec79ce73642e9e827bebd555d938155e13e0810f0d1bf10004450c9c"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\006行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "908a4882324482c19cebc29bfce46e582d4647e4a4aa7d83c3350cbccb11c3cd"
        for layer in layers
    )
    assert all(layer["frame_count"] == 40 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 5 for layer in layers)


def test_animal006_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/四角鹿.chr",
        "/char/任务/老驯鹿.chr",
        "/char/任务/驯鹿.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal006-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/0846a05b5f9198f07a5c.png"
    assert expected_hash == (
        "8d628df12f68b8f6ce2790b2827d6565c2c0a849cf45afbfbc2b6b7e1deddcfb"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\006死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "17dbc20998b0ffce83d8f4a25b9fbe1fc04caf8d4387538fb24fc8ea3ff5eab5"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_animal027_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/红蚂蚁.chr",
        "/Char/动物/027.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal027-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert module.ANIMAL027_TEMPLATE == "npc-template/npc-list/红蚂蚁"
    assert module.ANIMAL027_NAME == "红蚂蚁"
    assert relative == "enemies/sheets/327cc54c20c51cbd703e.png"
    assert expected_hash == (
        "ee4babb12d04e5de5247194b8756b2402b1af68a052e5ce6a8936eec72067ce3"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\027站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "5cdd19ec71b2a1132385974725e0397db72e63ef850ea3211c7885a0f963dc48"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["center_x"] == 119 for layer in layers)
    assert all(layer["center_y"] == 103 for layer in layers)
    assert all(layer["frame_ms"] == 160 for layer in layers)


def test_animal027_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/红蚂蚁.chr",
        "/Char/动物/027.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal027-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.ANIMAL027_TEMPLATE == "npc-template/npc-list/红蚂蚁"
    assert module.ANIMAL027_NAME == "红蚂蚁"
    assert relative == "enemies/sheets/3d10318f96082f7ff9bc.png"
    assert expected_hash == (
        "a500a3093d34409e28550eab6adc964dd225eed862f1a17b61537330f1781cbe"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\027攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "7254685e3d65b31952fd98e8002308c4a286730d447df38aed08caf1d5c62eef"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["center_x"] == 119 for layer in layers)
    assert all(layer["center_y"] == 103 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal027_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/红蚂蚁.chr",
        "/Char/动物/027.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal027-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert module.ANIMAL027_TEMPLATE == "npc-template/npc-list/红蚂蚁"
    assert module.ANIMAL027_NAME == "红蚂蚁"
    assert relative == "enemies/sheets/88eddac7ecb2234c1977.png"
    assert expected_hash == (
        "62b9b885507e478031f9260f603ed24e5aba10cc4917ac8552bf7a776b45447e"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\027死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "27ad469350d1ffd1e0bed31cff58013d295f7b50dec32ea8cf1887d2eebd7978"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["center_x"] == 119 for layer in layers)
    assert all(layer["center_y"] == 103 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal028_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/大马蜂.chr",
        "/char/任务/野蜂.chr",
        "/char/地图/华东/天台山/杀人蜂.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal028-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert module.ANIMAL028_TEMPLATE == "npc-template/npc-list/大马蜂"
    assert module.ANIMAL028_NAME == "大马蜂"
    assert relative == "enemies/sheets/464ee24c0dd35580e0c7.png"
    assert expected_hash == (
        "d646825bc28b905249e052b133bfd040488d59286b84abc7419cdb494a2d9c1b"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\028站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "37a48abaebb682174c3d26525802596cc50a632f8e805347c80171781411c260"
        for layer in layers
    )
    assert all(layer["frame_count"] == 96 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 12 for layer in layers)
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["center_x"] == 103 for layer in layers)
    assert all(layer["center_y"] == 119 for layer in layers)
    assert all(layer["frame_ms"] == 160 for layer in layers)


def test_animal028_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/大马蜂.chr",
        "/char/任务/野蜂.chr",
        "/char/地图/华东/天台山/杀人蜂.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal028-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert module.ANIMAL028_TEMPLATE == "npc-template/npc-list/大马蜂"
    assert module.ANIMAL028_NAME == "大马蜂"
    assert relative == "enemies/sheets/589a1335183512ff9f1f.png"
    assert expected_hash == (
        "2c485546dda1048f075f079de44d754d055a17d5db950e6ef4ce49042ca1c772"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\028行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "f3e258c932f7a110fc5048a2dd4b44d74d193843c808f44568b031b36128c549"
        for layer in layers
    )
    assert all(layer["frame_count"] == 48 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 6 for layer in layers)
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["center_x"] == 103 for layer in layers)
    assert all(layer["center_y"] == 119 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal028_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/大马蜂.chr",
        "/char/任务/野蜂.chr",
        "/char/地图/华东/天台山/杀人蜂.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal028-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.ANIMAL028_TEMPLATE == "npc-template/npc-list/大马蜂"
    assert module.ANIMAL028_NAME == "大马蜂"
    assert relative == "enemies/sheets/c728cf6b1211db808a55.png"
    assert expected_hash == (
        "29fa9d6b5ec7f66097ba7d4f923405257cb4242e44e58679b848c43c9c6d3b98"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\028攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "3a609033232366c31159ab3d0b5d2ef079e12565df467e96a8687e4160e0e94f"
        for layer in layers
    )
    assert all(layer["frame_count"] == 64 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 8 for layer in layers)
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["center_x"] == 103 for layer in layers)
    assert all(layer["center_y"] == 119 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal028_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/大马蜂.chr",
        "/char/任务/野蜂.chr",
        "/char/地图/华东/天台山/杀人蜂.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal028-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert module.ANIMAL028_TEMPLATE == "npc-template/npc-list/大马蜂"
    assert module.ANIMAL028_NAME == "大马蜂"
    assert relative == "enemies/sheets/2805e44f2ba16720e504.png"
    assert expected_hash == (
        "5e65fe1bfa15c67cb116e77caa2eb72e3b4577db5c501eb3e0ba7e8e5b993647"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\028死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "d466e6b81529f8859f5fbcb627a884f1d8b7001589f288107e7c2bffcead1b09"
        for layer in layers
    )
    assert all(layer["frame_count"] == 72 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 9 for layer in layers)
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["center_x"] == 103 for layer in layers)
    assert all(layer["center_y"] == 119 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal029_stand_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/七星洞/蝙蝠.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal029-stand-v2"]
    layer = manifest["visuals"][consumer]["actions"]["站立"]

    # Assert
    assert module.ANIMAL029_TEMPLATE == "npc-template/npc-list/蝙蝠"
    assert module.ANIMAL029_NAME == "蝙蝠"
    assert relative == "enemies/sheets/95f39ed654ef0de1498f.png"
    assert expected_hash == (
        "3c2e5919c5b43e3cd57abd1008cd0d8ce0e027bdc7b0616182544f2a39637733"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\029站立.Img"
    assert layer["image_digest"] == (
        "868ed4281846fcfa91aafc1ebb0afbd94f6a3bc291d1135253efe3555effc718"
    )
    assert layer["source_digest"] == (
        "595dcf853a1c31768484c9264432869d302be8de2e23943c38b2608d8fa3cdac"
    )
    assert layer["frame_count"] == 96
    assert layer["source_frame_count"] == 96
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 12
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 107
    assert layer["center_y"] == 123
    assert layer["first_frame_offset_y_by_direction"] == [
        84,
        74,
        68,
        68,
        71,
        68,
        68,
        74,
    ]
    assert layer["frame_ms"] == 160


def test_animal029_run_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/七星洞/蝙蝠.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal029-run-v2"]
    layer = manifest["visuals"][consumer]["actions"]["跑步"]

    # Assert
    assert module.ANIMAL029_TEMPLATE == "npc-template/npc-list/蝙蝠"
    assert module.ANIMAL029_NAME == "蝙蝠"
    assert relative == "enemies/sheets/bf9ba2b6f8b189c6b927.png"
    assert expected_hash == (
        "443ee6488e8de8efe03850908cea6242162a89925c91fef3054a6ed5773eb659"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\029行走.Img"
    assert layer["image_digest"] == (
        "963f8786d778c962f1e7ef592930b75c39a50d13b4056ee10579e5968f713539"
    )
    assert layer["source_digest"] == (
        "6d03960ad65f3c6a6cf588a8a23aff4eb7463392b52748f340517a696e77d2ae"
    )
    assert layer["frame_count"] == 48
    assert layer["source_frame_count"] == 48
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 6
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 107
    assert layer["center_y"] == 123
    assert layer["first_frame_offset_y_by_direction"] == [
        68,
        52,
        49,
        59,
        70,
        59,
        49,
        52,
    ]
    assert layer["frame_ms"] == 80


def test_animal029_attack_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/七星洞/蝙蝠.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal029-attack-v2"]
    layer = manifest["visuals"][consumer]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL029_TEMPLATE == "npc-template/npc-list/蝙蝠"
    assert module.ANIMAL029_NAME == "蝙蝠"
    assert relative == "enemies/sheets/7ed160ce151a180ba6a4.png"
    assert expected_hash == (
        "be0c98f83134707396346b6b071573fca664b43e9fb2d31931ea6a6c9176024b"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\029攻击.Img"
    assert layer["image_digest"] == (
        "e67a96c698f4dd86605608ed167d9150dd5f210544b2b68f3608667f247b7776"
    )
    assert layer["source_digest"] == (
        "2e56f7d7952ec5f50bef93ef2e5a1f1c7a12a344f653e8b3dc786571dd578164"
    )
    assert layer["frame_count"] == 152
    assert layer["source_frame_count"] == 152
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 19
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 107
    assert layer["center_y"] == 123
    assert layer["first_frame_offset_y_by_direction"] == [
        84,
        75,
        68,
        68,
        71,
        68,
        68,
        75,
    ]
    assert layer["frame_ms"] == 80


def test_animal029_death_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer = "/char/地图/华东/七星洞/蝙蝠.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal029-death-v2"]
    layer = manifest["visuals"][consumer]["actions"]["死亡"]

    # Assert
    assert module.ANIMAL029_TEMPLATE == "npc-template/npc-list/蝙蝠"
    assert module.ANIMAL029_NAME == "蝙蝠"
    assert relative == "enemies/sheets/bdd31c43a55eda6fb253.png"
    assert expected_hash == (
        "08f9abc9563357a90c7607b34c5c6f08848b0695b18372b9ad1dc9d839c49586"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\029死亡.Img"
    assert layer["image_digest"] == (
        "793790526284281cd9adbcba8de568198814a9b94a227b8a37a17844cfc9e83a"
    )
    assert layer["source_digest"] == (
        "7a2647a8301a1c73d3c99d4ffae257cbd2cceec96491e9eb5750908439a373ae"
    )
    assert layer["frame_count"] == 112
    assert layer["source_frame_count"] == 112
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 14
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 107
    assert layer["center_y"] == 123
    assert layer["first_frame_offset_y_by_direction"] == [
        83,
        73,
        67,
        67,
        70,
        67,
        67,
        73,
    ]
    assert layer["frame_ms"] == 80


def test_animal030_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/动物/030.chr",
        "/char/地图/华东/太湖/蛇精.chr",
        "/char/地图/华东/武夷山/眼镜蛇.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal030-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.ANIMAL030_TEMPLATE == "npc-template/npc-list/眼镜蛇"
    assert module.ANIMAL030_NAME == "眼镜蛇"
    assert relative == "enemies/sheets/a5e1094c66f2c419eab0.png"
    assert expected_hash == (
        "a187e1233d4a1a7ce8616443840c5428d56380b17a9f0f1a8d7eeac521c3f163"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\030攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "1bf2587cbd3754f060f222eb38794814c01d03fa4220ab17884f3f82a8466663"
        for layer in layers
    )
    assert all(
        layer["source_digest"]
        == "cd2e972cfdeda71db2e9619b8d56a0651b4422ed872c6120070a9842cddffb3a"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["source_frame_count"] == 80 for layer in layers)
    assert all(layer["trailing_frames"] == 0 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["center_x"] == 120 for layer in layers)
    assert all(layer["center_y"] == 103 for layer in layers)
    assert all(
        layer["first_frame_offset_y_by_direction"] == [65, 61, 62, 60, 57, 57, 59, 58]
        for layer in layers
    )
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal030_stand_partial_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/动物/030.chr",
        "/char/地图/华东/太湖/蛇精.chr",
        "/char/地图/华东/武夷山/眼镜蛇.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal030-stand-v2-with-original-direction"
    ]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert module.ANIMAL030_TEMPLATE == "npc-template/npc-list/眼镜蛇"
    assert module.ANIMAL030_NAME == "眼镜蛇"
    assert relative == "enemies/sheets/c7dd362c9e432c45f41d.png"
    assert expected_hash == (
        "7f14001b6f1658ad3641b8e9e7ccc6777ea8b5b403a2b0e5a66d93191f8343a6"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\030站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "993495e45f8b99d1d3480658ce4dcc82374286ee14cd23dfe81bd599aeb11777"
        for layer in layers
    )
    assert all(
        layer["source_digest"]
        == "6b9bb202bc04e4c9c7a99364d237c7ff4c50046ff07b01c83fbe3a0f8bccf6d5"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["source_frame_count"] == 80 for layer in layers)
    assert all(layer["trailing_frames"] == 0 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["center_x"] == 120 for layer in layers)
    assert all(layer["center_y"] == 103 for layer in layers)
    assert all(
        layer["first_frame_offset_y_by_direction"] == [62, 64, 62, 60, 58, 59, 62, 63]
        for layer in layers
    )
    assert all(layer["frame_ms"] == 160 for layer in layers)


def test_animal030_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/动物/030.chr",
        "/char/地图/华东/太湖/蛇精.chr",
        "/char/地图/华东/武夷山/眼镜蛇.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal030-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert module.ANIMAL030_TEMPLATE == "npc-template/npc-list/眼镜蛇"
    assert module.ANIMAL030_NAME == "眼镜蛇"
    assert relative == "enemies/sheets/a008995741380be0794a.png"
    assert expected_hash == (
        "20ce0314d6f88996abb62184dc3a97550a14cbe6d00e27acdcb989f58881d034"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\030行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "4fbc89dd758b75220753ce902e29436c9ef8764233b299ed3d94a35413660a1f"
        for layer in layers
    )
    assert all(
        layer["source_digest"]
        == "f31da6d4692277f877122cf85e3dae731b3415b10bd537aedbcf014be2be2c91"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["source_frame_count"] == 80 for layer in layers)
    assert all(layer["trailing_frames"] == 0 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["center_x"] == 120 for layer in layers)
    assert all(layer["center_y"] == 103 for layer in layers)
    assert all(
        layer["first_frame_offset_y_by_direction"] == [73, 82, 90, 77, 74, 80, 92, 82]
        for layer in layers
    )
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal030_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/动物/030.chr",
        "/char/地图/华东/太湖/蛇精.chr",
        "/char/地图/华东/武夷山/眼镜蛇.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal030-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert module.ANIMAL030_TEMPLATE == "npc-template/npc-list/眼镜蛇"
    assert module.ANIMAL030_NAME == "眼镜蛇"
    assert relative == "enemies/sheets/3cbc33f831c4c8c4a283.png"
    assert expected_hash == (
        "1ea7baa9c7003ee17892c41d4caa8f3bb50005051adc53aeef5ed73316916f8f"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\030死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "8dbab70c3ff8222d2c6b44abd895a500ad8b815e5e176d9cc22cab78d20d33cc"
        for layer in layers
    )
    assert all(
        layer["source_digest"]
        == "bb1ce2d1f2d2837d046dd859f43916b0145fde5d3a8b3e9bf8de9b285a5c7f9d"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["source_frame_count"] == 80 for layer in layers)
    assert all(layer["trailing_frames"] == 0 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 240 for layer in layers)
    assert all(layer["frame_height"] == 180 for layer in layers)
    assert all(layer["center_x"] == 120 for layer in layers)
    assert all(layer["center_y"] == 103 for layer in layers)
    assert all(
        layer["first_frame_offset_y_by_direction"] == [70, 72, 76, 64, 58, 67, 78, 78]
        for layer in layers
    )
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal031_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/动物/031.chr",
        "/char/地图/华东/武夷山/蝮蛇.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal031-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.ANIMAL031_TEMPLATE == "npc-template/npc-list/蝮蛇"
    assert module.ANIMAL031_NAME == "蝮蛇"
    assert relative == "enemies/sheets/4ded1768a73344eee89e.png"
    assert expected_hash == (
        "55c1350a40a15b64cd3a9d72bfd1424f30a13faa45f0f2359d70dfc47604b1b3"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\031攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "f91ea2e278a6fa356b8b554da3f180a8f9e32679a9c0b9a55c3c2039115a7e93"
        for layer in layers
    )
    assert [layer["source_digest"] for layer in layers] == [
        "bf396c4b451b401e4debf9537d0d90794a55b9c86353b474a26803c838f3b94e",
        "8e2054e20f6db76efcdec5cda3698cc060d3f1488b3ec01b36fe3c37f2f5f788",
    ]
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["source_frame_count"] == 80 for layer in layers)
    assert all(layer["trailing_frames"] == 0 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 320 for layer in layers)
    assert all(layer["frame_height"] == 240 for layer in layers)
    assert all(layer["center_x"] == 161 for layer in layers)
    assert all(layer["center_y"] == 152 for layer in layers)
    assert all(
        layer["first_frame_offset_y_by_direction"]
        == [104, 119, 114, 108, 106, 110, 118, 119]
        for layer in layers
    )
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal032_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/动物/032.chr",
        "/char/地图/华东/武夷山/竹叶青.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal032-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.ANIMAL032_TEMPLATE == "npc-template/npc-list/竹叶青"
    assert module.ANIMAL032_NAME == "竹叶青"
    assert relative == "enemies/sheets/53cf1614bedc365261dc.png"
    assert expected_hash == (
        "f3ba95c80357323cc3c0a7197821b3079ab1dee6d8ead2f338acce76f5748a16"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\032攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "c27d6337167904bf8933a9cc6a8361831474d5988e6a50c1c21fd2a8caca7dec"
        for layer in layers
    )
    assert all(
        layer["source_digest"]
        == "93720490e35fbcf64ed265d7cacbb2a4802b9476b9e509bccc69dc6698ad35b2"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["source_frame_count"] == 80 for layer in layers)
    assert all(layer["trailing_frames"] == 0 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 320 for layer in layers)
    assert all(layer["frame_height"] == 240 for layer in layers)
    assert all(layer["center_x"] == 162 for layer in layers)
    assert all(layer["center_y"] == 156 for layer in layers)
    assert all(
        layer["first_frame_offset_y_by_direction"]
        == [94, 115, 145, 135, 125, 124, 133, 108]
        for layer in layers
    )
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal032_attack_is_observed_through_natural_pet_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal032_fixture_ground = click_clear_ground(browser)")
    end = source.index(
        "# Arrange: detach the starter pet before replacing the combat bamboo",
        start,
    )
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL032_TEMPLATE)')
    observation = flow.index('report["animal032_attack_consumer"]')

    # Assert
    assert click < preview < observation
    assert "render_intent?.action==='攻击'" in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal033_attack_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal033-attack-v2"]
    layer = manifest["visuals"]["/Char/动物/033.chr"]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL033_TEMPLATE == "npc-template/npc-list/碧玉螳螂"
    assert module.ANIMAL033_NAME == "碧玉螳螂"
    assert relative == "enemies/sheets/f54b5cf2af925cd166b7.png"
    assert expected_hash == (
        "452b822546a5dddc97f79101c01d0c1c5e0b3c546143262799cb588f31f69cb8"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\033攻击.Img"
    assert layer["image_digest"] == (
        "a70d563b281a1612897c2f85df11b65e5ac1403aa4af527b54104edfaac8b7ed"
    )
    assert layer["source_digest"] == (
        "70483f662d117931d2550a6d4889dca17418a20dd9faba2458f78b9b2238a0fd"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 120
    assert layer["center_y"] == 127
    assert layer["first_frame_offset_y_by_direction"] == [
        67,
        65,
        61,
        55,
        49,
        47,
        53,
        63,
    ]
    assert layer["frame_ms"] == 80


def test_animal033_attack_is_observed_through_natural_pet_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal033_fixture_ground = click_clear_ground(browser)")
    end = source.index(
        "# Arrange: after the independent death assertion, replace the actor",
        start,
    )
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL033_TEMPLATE)')
    run_observation = flow.index('report["animal033_run_consumer"]')
    observation = flow.index('report["animal033_attack_consumer"]')

    # Assert
    assert click < preview < run_observation < observation
    assert "t.chr_file?.toLowerCase()==='/char/动物/033.chr'" in flow
    assert "render_intent?.action==='跑步'" in flow
    assert "render_intent?.action==='攻击'" in flow
    assert 'expected_sheet_id("animal033-run-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal034_attack_v2_is_bound_to_both_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal034-attack-v2"]
    generic = manifest["visuals"]["/Char/动物/034.chr"]["actions"]["攻击"]
    source_backed = manifest["visuals"]["/Char/地图/华中/武陵源/赤蜈蚣.chr"]["actions"][
        "攻击"
    ]

    # Assert
    assert module.ANIMAL034_TEMPLATE == "npc-template/npc-list/赤蜈蚣"
    assert module.ANIMAL034_NAME == "赤蜈蚣"
    assert relative == "enemies/sheets/a01ab08fd7fec7538ada.png"
    assert expected_hash == (
        "63e391cdbb4d1f183e78eecd3e690fcdce43bc9be43c43e78c7bb615dcdc57ce"
    )
    assert generic == source_backed
    assert source_backed["sheet"] == "/static/" + relative
    assert source_backed["image_ref"] == "\\Npc\\动物\\034攻击.Img"
    assert source_backed["image_digest"] == (
        "3db25ec7c085256bf91838e95babef82bfc31309fed3fb7b5074d0cca9f75b10"
    )
    assert source_backed["source_digest"] == (
        "b527c35b809a9e37bfdc5da4681e22534ac980bb62adb6797c12eef38143da55"
    )
    assert source_backed["frame_count"] == 72
    assert source_backed["source_frame_count"] == 72
    assert source_backed["trailing_frames"] == 0
    assert source_backed["directions"] == 8
    assert source_backed["frames_per_direction"] == 9
    assert source_backed["frame_width"] == 240
    assert source_backed["frame_height"] == 180
    assert source_backed["center_x"] == 121
    assert source_backed["center_y"] == 103
    assert source_backed["first_frame_offset_y_by_direction"] == [
        84,
        87,
        83,
        76,
        73,
        74,
        85,
        88,
    ]
    assert source_backed["frame_ms"] == 80


def test_animal034_stand_v2_is_bound_to_both_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal034-stand-v2"]
    generic = manifest["visuals"]["/Char/动物/034.chr"]["actions"]["站立"]
    source_backed = manifest["visuals"]["/Char/地图/华中/武陵源/赤蜈蚣.chr"]["actions"][
        "站立"
    ]

    # Assert
    assert relative == "enemies/sheets/410f4ecbe778b3b09162.png"
    assert expected_hash == (
        "1624437eeefe98eb3038015ab5452212b8065c1c70301432fbae26822425b297"
    )
    assert generic == source_backed
    assert source_backed["sheet"] == "/static/" + relative
    assert source_backed["image_ref"] == "\\Npc\\动物\\034站立.Img"
    assert source_backed["image_digest"] == (
        "2c8bf152a71d59dbf08b960d19969ac319b0f72f01a42f2baeba91589a4793b7"
    )
    assert source_backed["source_digest"] == (
        "3ab941bd5aaf8bd70cb707cf716bafac2b957884e1b51261c1d2d6cc4ceb9df0"
    )
    assert source_backed["frame_count"] == 72
    assert source_backed["source_frame_count"] == 72
    assert source_backed["trailing_frames"] == 0
    assert source_backed["directions"] == 8
    assert source_backed["frames_per_direction"] == 9
    assert source_backed["frame_width"] == 240
    assert source_backed["frame_height"] == 180
    assert source_backed["center_x"] == 121
    assert source_backed["center_y"] == 103
    assert source_backed["first_frame_offset_y_by_direction"] == [
        84,
        87,
        83,
        76,
        74,
        80,
        93,
        88,
    ]
    assert source_backed["frame_ms"] == 160


def test_animal034_run_v2_is_bound_to_both_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal034-run-v2"]
    generic = manifest["visuals"]["/Char/动物/034.chr"]["actions"]["跑步"]
    source_backed = manifest["visuals"]["/Char/地图/华中/武陵源/赤蜈蚣.chr"]["actions"][
        "跑步"
    ]

    # Assert
    assert relative == "enemies/sheets/c781c084ff8658052a84.png"
    assert expected_hash == (
        "45ea31394b6e20ca4be2b9681da61609ed170672db3cd8c4b38a9b0f84699177"
    )
    assert generic == source_backed
    assert source_backed["sheet"] == "/static/" + relative
    assert source_backed["image_ref"] == "\\Npc\\动物\\034行走.Img"
    assert source_backed["image_digest"] == (
        "97982c736b921d6ce72c7c6cab359fbbe361456a37a992088006499d0f22d8ca"
    )
    assert source_backed["source_digest"] == (
        "dc5db23aba0772bcf22e1b4cfc7633ea7eab1d01794c2d4cce35055716680c46"
    )
    assert source_backed["frame_count"] == 72
    assert source_backed["source_frame_count"] == 72
    assert source_backed["trailing_frames"] == 0
    assert source_backed["directions"] == 8
    assert source_backed["frames_per_direction"] == 9
    assert source_backed["frame_width"] == 240
    assert source_backed["frame_height"] == 180
    assert source_backed["center_x"] == 121
    assert source_backed["center_y"] == 103
    assert source_backed["first_frame_offset_y_by_direction"] == [
        84,
        87,
        83,
        76,
        73,
        74,
        85,
        88,
    ]
    assert source_backed["frame_ms"] == 80


def test_animal034_stand_is_observed_before_combat_without_forcing_action():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index(
        "# Arrange: install the source-backed 武陵源赤蜈蚣 through the ordinary"
    )
    end = source.index("animal034_fixture_ground = click_clear_ground(browser)", start)
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewactor " + ANIMAL034_TEMPLATE)')
    observation = flow.index('report["animal034_stand_consumer"]')

    # Assert
    assert preview < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华中/武陵源/赤蜈蚣.chr'" in flow
    assert "render_intent?.action==='站立'" in flow
    assert 'expected_sheet_id("animal034-stand-v2")' in flow
    assert "previewpetcombat" not in flow
    assert "force" not in flow.lower()


def test_animal034_run_and_attack_are_observed_through_natural_pet_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal034_fixture_ground = click_clear_ground(browser)")
    end = source.index(
        "# Arrange: after the independent death assertion, replace the actor",
        start,
    )
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL034_TEMPLATE)')
    run_observation = flow.index('report["animal034_run_consumer"]')
    observation = flow.index('report["animal034_attack_consumer"]')

    # Assert
    assert click < preview < run_observation < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华中/武陵源/赤蜈蚣.chr'" in flow
    assert "render_intent?.action==='跑步'" in flow
    assert "render_intent?.action==='攻击'" in flow
    assert 'expected_sheet_id("animal034-run-v2")' in flow
    assert 'expected_sheet_id("animal034-attack-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal035_attack_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal035-attack-v2"]
    layer = manifest["visuals"]["/Char/地图/华中/桐柏山/蜥蜴.chr"]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL035_TEMPLATE == "npc-template/npc-list/蜥蜴"
    assert module.ANIMAL035_NAME == "蜥蜴"
    assert relative == "enemies/sheets/3e3471c4ea82030af757.png"
    assert expected_hash == (
        "428a9da4a60cb45abbe772a1696f458bf0c258bee4c5eff0d23e8dd317a18247"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\035攻击.Img"
    assert layer["image_digest"] == (
        "7b5d06b2bc3cad7b1b55427f687a5a0f4fb2548dc725056d557d2da023839dfe"
    )
    assert layer["source_digest"] == (
        "7dbd49023a8f2ea7a496ae425c246db8747e3d93511ae38c2cda1fd07b3cff54"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 122
    assert layer["center_y"] == 115
    assert layer["first_frame_offset_y_by_direction"] == [
        65,
        80,
        99,
        94,
        93,
        94,
        100,
        81,
    ]
    assert layer["frame_ms"] == 80


def test_animal035_stand_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal035-stand-v2"]
    layer = manifest["visuals"]["/Char/地图/华中/桐柏山/蜥蜴.chr"]["actions"]["站立"]

    # Assert
    assert module.ANIMAL035_TEMPLATE == "npc-template/npc-list/蜥蜴"
    assert module.ANIMAL035_NAME == "蜥蜴"
    assert relative == "enemies/sheets/3dddb165a78e61653db1.png"
    assert expected_hash == (
        "b0dd8b8c6c92f82cc8b63980a3bfc4294206da43fce8cc81dd276018f5445fc4"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\035站立.Img"
    assert layer["image_digest"] == (
        "8a86995d6dd3eb437267541e7a4ce4efec2fa87cfe3546dc1e01c336562b01fa"
    )
    assert layer["source_digest"] == (
        "29c1a7982b6d4438ad770b173f379aa190e77dd701e067873e863794251c0b22"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 122
    assert layer["center_y"] == 115
    assert layer["first_frame_offset_y_by_direction"] == [
        34,
        56,
        93,
        93,
        90,
        90,
        70,
        40,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 160


def test_animal035_stand_is_observed_before_combat_without_forcing_action():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index(
        "# Arrange: install the source-backed 桐柏山蜥蜴 through the ordinary"
    )
    end = source.index("animal035_fixture_ground = click_clear_ground(browser)", start)
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewactor " + ANIMAL035_TEMPLATE)')
    observation = flow.index('report["animal035_stand_consumer"]')

    # Assert
    assert preview < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华中/桐柏山/蜥蜴.chr'" in flow
    assert "render_intent?.action==='站立'" in flow
    assert 'expected_sheet_id("animal035-stand-v2")' in flow
    assert "previewpetcombat" not in flow
    assert "force" not in flow.lower()


def test_animal035_run_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal035-run-v2"]
    layer = manifest["visuals"]["/Char/地图/华中/桐柏山/蜥蜴.chr"]["actions"]["跑步"]

    # Assert
    assert module.ANIMAL035_TEMPLATE == "npc-template/npc-list/蜥蜴"
    assert module.ANIMAL035_NAME == "蜥蜴"
    assert relative == "enemies/sheets/6809c55f535e8c051062.png"
    assert expected_hash == (
        "23059f03e6964a7cd5f6a9f3cd654ffedb6e1db82b6780a4bcae646e5cec17e2"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\035行走.Img"
    assert layer["image_digest"] == (
        "61299e92b09225abee58f1c2940e87e29c059ed8196c9b2a11716cf44f950c06"
    )
    assert layer["source_digest"] == (
        "b51039ed621e4c91f5ca6d41ba5e48af8af0e90b318a148904dcd51f28e1fc95"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 122
    assert layer["center_y"] == 115
    assert layer["first_frame_offset_y_by_direction"] == [
        62,
        66,
        97,
        97,
        94,
        93,
        98,
        86,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal035_run_and_attack_are_observed_through_natural_pet_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal035_fixture_ground = click_clear_ground(browser)")
    end = source.index(
        "# Arrange: after the independent death assertion, replace the actor",
        start,
    )
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL035_TEMPLATE)')
    run_observation = flow.index('report["animal035_run_consumer"]')
    observation = flow.index('report["animal035_attack_consumer"]')

    # Assert
    assert click < preview < run_observation < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华中/桐柏山/蜥蜴.chr'" in flow
    assert "render_intent?.action==='跑步'" in flow
    assert "render_intent?.action==='攻击'" in flow
    assert 'expected_sheet_id("animal035-run-v2")' in flow
    assert 'expected_sheet_id("animal035-attack-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal035_death_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal035-death-v2"]
    layer = manifest["visuals"]["/Char/地图/华中/桐柏山/蜥蜴.chr"]["actions"]["死亡"]

    # Assert
    assert module.ANIMAL035_TEMPLATE == "npc-template/npc-list/蜥蜴"
    assert module.ANIMAL035_NAME == "蜥蜴"
    assert relative == "enemies/sheets/d5c3ea899a8ee2e1df3b.png"
    assert expected_hash == (
        "59518c70bd4df22e4ff74e71cdd550959f12cf548029b1331ac9596f19a10a09"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\035死亡.Img"
    assert layer["image_digest"] == (
        "ef5b91b7479e9cd3fc6aef3f65ef682da04d2f32fcde2186072fe85eff692aef"
    )
    assert layer["source_digest"] == (
        "917221b464c071db829d43466c15dcc9223249b04ef3c8981ce8a1852b2e0f3a"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 122
    assert layer["center_y"] == 115
    assert layer["first_frame_offset_y_by_direction"] == [
        46,
        58,
        93,
        96,
        92,
        92,
        97,
        63,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal035_death_is_observed_through_natural_player_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('report["pet_detached_for_animal035_death"]')
    end = source.index(
        "# Arrange: after the independent death assertion, replace the actor",
        start,
    )
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewreward " + ANIMAL035_TEMPLATE)')
    attack = flow.index('json.dumps("attacknow " + NPC001_TARGET_ID)')
    observation = flow.index('report["animal035_death_consumer"]')

    # Assert
    assert preview < attack < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华中/桐柏山/蜥蜴.chr'" in flow
    assert "t.source_hp===1" in flow
    assert "t.source_hp===0" in flow
    assert "t.render_intent?.action==='死亡'" in flow
    assert 'expected_sheet_id("animal035-death-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal036_attack_v2_is_bound_to_both_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_paths = [
        "/char/动物/036.chr",
        "/Char/地图/华中/武陵源/野蝎子.chr",
    ]

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal036-attack-v2"]
    layers = [manifest["visuals"][path]["actions"]["攻击"] for path in consumer_paths]

    # Assert
    assert module.ANIMAL036_TEMPLATE == "npc-template/npc-list/野蝎子"
    assert module.ANIMAL036_NAME == "野蝎子"
    assert relative == "enemies/sheets/45a62d35cd2cbc1d31e5.png"
    assert expected_hash == (
        "83cfcb0690b3e6de30a65c8b5d4516923cf676e11840bbeae1942cd18e18089d"
    )
    assert layers[0] == layers[1]
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\036攻击.Img"
    assert layer["image_digest"] == (
        "4d1ae005c56d5c2dc39b3cf5ef3191002f4cdb2caaed23902b9e0adfe23fde60"
    )
    assert layer["source_digest"] == (
        "d5190ae223429c663ef4ab86cd3d3a5ef85c55d0d0d032d0f9e009dee15b2226"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 126
    assert layer["center_y"] == 100
    assert layer["first_frame_offset_y_by_direction"] == [
        76,
        76,
        81,
        82,
        81,
        86,
        82,
        77,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal036_attack_is_observed_through_natural_pet_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal036_fixture_ground = click_clear_ground(browser)")
    end = source.index(
        "# Arrange: after the independent death assertion, replace the actor",
        start,
    )
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL036_TEMPLATE)')
    observation = flow.index('report["animal036_attack_consumer"]')

    # Assert
    assert click < preview < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华中/武陵源/野蝎子.chr'" in flow
    assert "render_intent?.action==='攻击'" in flow
    assert 'expected_sheet_id("animal036-attack-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal037_attack_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_path = "/char/地图/华东/仙霞岭秘道/雪貂.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal037-attack-v2"]
    layer = manifest["visuals"][consumer_path]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL037_TEMPLATE == "npc-template/npc-list/雪貂"
    assert module.ANIMAL037_NAME == "雪貂"
    assert relative == "enemies/sheets/e3878cbe12bb36d951aa.png"
    assert expected_hash == (
        "17eb503e292bfcac81d8dde3658e6a9c5228852a159fe20dc97684190d69a370"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\037攻击.Img"
    assert layer["image_digest"] == (
        "e15cf8aeac827fbc3c76da00dc4058306444db33e222b2fa683bb93593480ad8"
    )
    assert layer["source_digest"] == (
        "71199c0974b59831609adf71e5dcfeeab1dadaf86733607173cdc5981879dcb2"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 119
    assert layer["center_y"] == 102
    assert layer["first_frame_offset_y_by_direction"] == [
        78,
        78,
        79,
        76,
        71,
        76,
        80,
        78,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal037_death_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_path = "/char/地图/华东/仙霞岭秘道/雪貂.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal037-death-v2"]
    layer = manifest["visuals"][consumer_path]["actions"]["死亡"]

    # Assert
    assert module.ANIMAL037_TEMPLATE == "npc-template/npc-list/雪貂"
    assert module.ANIMAL037_NAME == "雪貂"
    assert relative == "enemies/sheets/975be3bb82eced39105f.png"
    assert expected_hash == (
        "ff961f3cedec3598b799c104b11d5e6131eae7ebfa301cb690df3c2f4b8dffbe"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\037死亡.Img"
    assert layer["image_digest"] == (
        "dab8ec414389c3f615dba8ac13af6b277c255d77740f78adc494a3187170e8db"
    )
    assert layer["source_digest"] == (
        "f0c9a96734728a558ecbdfa26beb55745169c714e3bd4471e1cff22ca76dc200"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 119
    assert layer["center_y"] == 102
    assert layer["first_frame_offset_y_by_direction"] == [
        68,
        71,
        79,
        68,
        63,
        67,
        79,
        77,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal037_stand_v2_is_bound_to_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_path = "/char/地图/华东/仙霞岭秘道/雪貂.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal037-stand-v2"]
    layer = manifest["visuals"][consumer_path]["actions"]["站立"]

    # Assert
    assert module.ANIMAL037_TEMPLATE == "npc-template/npc-list/雪貂"
    assert module.ANIMAL037_NAME == "雪貂"
    assert relative == "enemies/sheets/119a6082026ca6f3c3df.png"
    assert expected_hash == (
        "aba920ecf8443e37a3ee4e288ea24ffdd7933a8a4764b69158dbe53d3b1908fd"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\037站立.Img"
    assert layer["image_digest"] == (
        "20394e9dd1ec80f2ea62d52af429946d535d9b894d7f736c7c5c9b9db6d8fda2"
    )
    assert layer["source_digest"] == (
        "3990731e4ae52d96d49d8ee82e361d6d8fae8aabfd6a6ed0043453cd4aa25ae5"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 119
    assert layer["center_y"] == 102
    assert layer["first_frame_offset_y_by_direction"] == [
        67,
        69,
        80,
        73,
        68,
        73,
        81,
        77,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 160


def test_animal037_attack_is_observed_through_natural_pet_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal037_fixture_ground = click_clear_ground(browser)")
    end = source.index(
        "# Arrange: detach the starter pet before replacing the attacking",
        start,
    )
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL037_TEMPLATE)')
    observation = flow.index('report["animal037_attack_consumer"]')

    # Assert
    assert click < preview < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/仙霞岭秘道/雪貂.chr'" in flow
    assert "render_intent?.action==='攻击'" in flow
    assert 'expected_sheet_id("animal037-attack-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal037_stand_is_observed_through_natural_reward_fixture():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('report["pet_detached_for_animal037_death"]')
    end = source.index("arranged_animal037_death = browser.ev", start)
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewreward " + ANIMAL037_TEMPLATE)')
    observation = flow.index('report["animal037_stand_consumer"]')

    # Assert
    assert preview < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/仙霞岭秘道/雪貂.chr'" in flow
    assert "t.source_hp===1" in flow
    assert "t.render_intent?.action==='站立'" in flow
    assert 'expected_sheet_id("animal037-stand-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal037_death_is_observed_through_natural_player_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('report["pet_detached_for_animal037_death"]')
    end = source.index(
        "# Arrange: after the independent death assertion, replace the actor",
        start,
    )
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewreward " + ANIMAL037_TEMPLATE)')
    attack = flow.index('json.dumps("attacknow " + NPC001_TARGET_ID)')
    observation = flow.index('report["animal037_death_consumer"]')

    # Assert
    assert preview < attack < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/仙霞岭秘道/雪貂.chr'" in flow
    assert "t.source_hp===1" in flow
    assert "t.source_hp===0" in flow
    assert "t.render_intent?.action==='死亡'" in flow
    assert 'expected_sheet_id("animal037-death-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal038_run_v2_is_bound_to_both_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_paths = [
        "/Char/动物/038.chr",
        "/char/地图/华东/桃花岛/刺猬.chr",
    ]

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal038-run-v2"]
    layers = [manifest["visuals"][path]["actions"]["跑步"] for path in consumer_paths]

    # Assert
    assert module.ANIMAL038_TEMPLATE == "npc-template/npc-list/刺猬"
    assert module.ANIMAL038_NAME == "刺猬"
    assert relative == "enemies/sheets/40d333436c888b3c6214.png"
    assert expected_hash == (
        "65a1f3aa19ab8d0db6c7ed90a7300762b5d77a266f554e484a1a93f54a892cbb"
    )
    assert layers[0] == layers[1]
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\038行走.Img"
    assert layer["image_digest"] == (
        "aaa6469ce70025915250766be7ddb34ef30834ee6c5eea43a7f0a4cf0cbc6cbc"
    )
    assert layer["source_digest"] == (
        "b12b7d459a67d4361f76a393b70efab0bd3ffc9c60cb072e3f20e97e1bd44cb4"
    )
    assert layer["frame_count"] == 72
    assert layer["source_frame_count"] == 72
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 9
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 120
    assert layer["center_y"] == 112
    assert layer["first_frame_offset_y_by_direction"] == [
        90,
        90,
        90,
        88,
        87,
        88,
        90,
        90,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal039_run_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_path = "/char/地图/华东/天目山/狂牛.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal039-run-v2"]
    layer = manifest["visuals"][consumer_path]["actions"]["跑步"]

    # Assert
    assert module.ANIMAL039_TEMPLATE == "npc-template/npc-list/狂牛"
    assert module.ANIMAL039_NAME == "狂牛"
    assert relative == "enemies/sheets/bc700f58d01810351013.png"
    assert expected_hash == (
        "cec4d0cca210a414182b83c19de345c8b00eb61356753cf98c628473f7797ed8"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\039行走.Img"
    assert layer["image_digest"] == (
        "95041faea23dcc9070e0c1ef74b97ee9afb9ade05bee7fbd31a12ebbf90d5993"
    )
    assert layer["source_digest"] == (
        "ea5f1d8d6ea88f2a922da41e0141ae775ff47343ee12e6ff54549ea6bc79f3dc"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 120
    assert layer["center_y"] == 104
    assert layer["first_frame_offset_y_by_direction"] == [
        37,
        43,
        47,
        32,
        28,
        31,
        47,
        42,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal039_stand_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_path = "/char/地图/华东/天目山/狂牛.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal039-stand-v2"]
    layer = manifest["visuals"][consumer_path]["actions"]["站立"]

    # Assert
    assert module.ANIMAL039_TEMPLATE == "npc-template/npc-list/狂牛"
    assert module.ANIMAL039_NAME == "狂牛"
    assert relative == "enemies/sheets/1d1f899438a38cafd945.png"
    assert expected_hash == (
        "f781ae1a9be613a730c6d681f754567b4b518e6b3fada14a52c2a99fa9c767a5"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\039站立.Img"
    assert layer["image_digest"] == (
        "2d7c86c478e84fde72a6688355f5637a901c5ee553848466f2baab482ba7b09a"
    )
    assert layer["source_digest"] == (
        "0ac0cf4c502e4f6119cc467e0f82f5d9531865339c1b9884f73e0530a59c79b8"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 120
    assert layer["center_y"] == 104
    assert layer["first_frame_offset_y_by_direction"] == [
        37,
        43,
        47,
        32,
        29,
        32,
        47,
        42,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 160


def test_animal039_attack_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_path = "/char/地图/华东/天目山/狂牛.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal039-attack-v2"]
    layer = manifest["visuals"][consumer_path]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL039_TEMPLATE == "npc-template/npc-list/狂牛"
    assert module.ANIMAL039_NAME == "狂牛"
    assert relative == "enemies/sheets/039c2bcf7dd5ee784b58.png"
    assert expected_hash == (
        "918f03de7d291fc0c0617dfcda2ca9490b7163d089378f88de7dbe6ff1a4a81a"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\039攻击.Img"
    assert layer["image_digest"] == (
        "23d16b2eaf19f7dbd96037e7a2d62eb4e206be536f40eacfab9f3a0359c1cabe"
    )
    assert layer["source_digest"] == (
        "a9054a1b81628de472c401744dfb68d1f9d66082b79815d4f85b5af9d92f6761"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 120
    assert layer["center_y"] == 104
    assert layer["first_frame_offset_y_by_direction"] == [
        37,
        43,
        46,
        30,
        27,
        31,
        48,
        43,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal039_death_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_path = "/char/地图/华东/天目山/狂牛.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal039-death-v2"]
    layer = manifest["visuals"][consumer_path]["actions"]["死亡"]

    # Assert
    assert relative == "enemies/sheets/819625485629e987109e.png"
    assert expected_hash == (
        "d0a03ed576c9655c070f7b3536150509b09cd8fd8c5785791016f5b09572ec39"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\039死亡.Img"
    assert layer["image_digest"] == (
        "49c3ae81dd26a41fa8016e301a051cdf16db9ee95967b616e6aada5fb8bef88f"
    )
    assert layer["source_digest"] == (
        "3727fa7d5560d58ed9eb31212d26dca1726be1c6ab6da00717e6142f40ab18cc"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 120
    assert layer["center_y"] == 104
    assert layer["first_frame_offset_y_by_direction"] == [
        36,
        43,
        47,
        32,
        29,
        32,
        47,
        42,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal040_run_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_path = "/char/地图/华东/杭州城/蓝蝴蝶.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal040-run-v2"]
    layer = manifest["visuals"][consumer_path]["actions"]["跑步"]

    # Assert
    assert module.ANIMAL040_TEMPLATE == "npc-template/npc-list/蓝蝴蝶"
    assert module.ANIMAL040_NAME == "蓝蝴蝶"
    assert relative == "enemies/sheets/bddcdcbaedb035854a51.png"
    assert expected_hash == (
        "72179edc62354862550349761ca18012598648499d31e789b8aea49a567c916c"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\040行走.Img"
    assert layer["image_digest"] == (
        "ede6eba3f172cda1455444cb336aacf51668b3f80790f31772db5bc7664718c0"
    )
    assert layer["source_digest"] == (
        "7afacdfe6d6d9dd5bf30e1b71a0b8d1a1b81d10d9076c151f94446f3a9bbd22c"
    )
    assert layer["frame_count"] == 40
    assert layer["source_frame_count"] == 40
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 5
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["center_x"] == 160
    assert layer["center_y"] == 161
    assert layer["first_frame_offset_y_by_direction"] == [
        95,
        88,
        83,
        81,
        83,
        81,
        83,
        88,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal040_stand_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_path = "/char/地图/华东/杭州城/蓝蝴蝶.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal040-stand-v2"]
    layer = manifest["visuals"][consumer_path]["actions"]["站立"]

    # Assert
    assert module.ANIMAL040_TEMPLATE == "npc-template/npc-list/蓝蝴蝶"
    assert module.ANIMAL040_NAME == "蓝蝴蝶"
    assert relative == "enemies/sheets/34225b7a75fa4ce2b618.png"
    assert expected_hash == (
        "dab23d764731ec261146ca613fb67b7cec14241bb03ce8e4cafda2f99f2bef6c"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\040站立.Img"
    assert layer["image_digest"] == (
        "aa078c190eea11a190766dd3d6666518681baf2e4c3ef91674d254fd8c2383e1"
    )
    assert layer["source_digest"] == (
        "47fb167bf705d03043902037c3450e5b6a46e5596461d0a820222009e4c7a713"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["center_x"] == 160
    assert layer["center_y"] == 161
    assert layer["first_frame_offset_y_by_direction"] == [
        95,
        88,
        83,
        81,
        83,
        81,
        83,
        88,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 160


def test_animal040_attack_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_path = "/char/地图/华东/杭州城/蓝蝴蝶.chr"

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal040-attack-v2"]
    layer = manifest["visuals"][consumer_path]["actions"]["攻击"]

    # Assert
    assert module.ANIMAL040_TEMPLATE == "npc-template/npc-list/蓝蝴蝶"
    assert module.ANIMAL040_NAME == "蓝蝴蝶"
    assert relative == "enemies/sheets/338a18e19183b7ae7628.png"
    assert expected_hash == (
        "c5f496e8facc0a6b8958e1534b62eb4666641da479cf14daf4fe52a2850ebd62"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\040攻击.Img"
    assert layer["image_digest"] == (
        "31e36594d0c85f4293e62580bb5f6505c1b16bee51f4ecfe2350392aead5ea4d"
    )
    assert layer["source_digest"] == (
        "0a8bf13b8c04da56dd839037c76a186f24b7dcf2244ce201e10fc97f5f77b780"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 320
    assert layer["frame_height"] == 240
    assert layer["center_x"] == 160
    assert layer["center_y"] == 161
    assert layer["first_frame_offset_y_by_direction"] == [
        95,
        88,
        83,
        81,
        83,
        81,
        83,
        88,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal040_stand_is_observed_before_natural_pet_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index(
        "# Arrange: ask the server to create the canonical 杭州城蓝蝴蝶"
    )
    end = source.index("animal040_fixture_ground = click_clear_ground(browser)", start)
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewactor " + ANIMAL040_TEMPLATE)')
    observation = flow.index('report["animal040_stand_consumer"]')

    # Assert
    assert preview < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/杭州城/蓝蝴蝶.chr'" in flow
    assert "t.source_hp>0" in flow
    assert "t.render_intent?.action==='站立'" in flow
    assert 'expected_sheet_id("animal040-stand-v2")' in flow
    assert 'EXPECTED_ASSETS["animal040-stand-v2"][1]' in flow
    assert "previewpetcombat" not in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal040_attack_is_observed_through_natural_pet_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal040_fixture_ground = click_clear_ground(browser)")
    end = source.index("monster004_fixture_ground = click_clear_ground(browser)", start)
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL040_TEMPLATE)')
    observation = flow.index('report["animal040_attack_consumer"]')

    # Assert
    assert click < preview < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/杭州城/蓝蝴蝶.chr'" in flow
    assert "t.source_hp>0" in flow
    assert "t.render_intent?.action==='攻击'" in flow
    assert 'expected_sheet_id("animal040-attack-v2")' in flow
    assert 'EXPECTED_ASSETS["animal040-attack-v2"][1]' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal040_run_is_observed_before_natural_pet_combat_attack():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal040_fixture_ground = click_clear_ground(browser)")
    end = source.index('report["animal040_attack_consumer"]', start)
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL040_TEMPLATE)')
    run = flow.index('report["animal040_run_consumer"]')

    # Assert
    assert click < preview < run
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/杭州城/蓝蝴蝶.chr'" in flow
    assert "t.source_hp>0" in flow
    assert "t.render_intent?.action==='跑步'" in flow
    assert 'expected_sheet_id("animal040-run-v2")' in flow
    assert 'EXPECTED_ASSETS["animal040-run-v2"][1]' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal041_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_paths = [
        "/Char/动物/041.chr",
        "/char/地图/华东/杭州城/红蝴蝶.chr",
    ]

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal041-stand-v2"]
    layers = [manifest["visuals"][path]["actions"]["站立"] for path in consumer_paths]

    # Assert
    assert module.ANIMAL041_TEMPLATE == "npc-template/npc-list/红蝴蝶"
    assert module.ANIMAL041_NAME == "红蝴蝶"
    assert relative == "enemies/sheets/8edd98a73ab492718761.png"
    assert expected_hash == (
        "ddb815ad8716c1da8bf216fd5aa4e11ef3ae433a204068d2a9603b9a836c7e38"
    )
    assert layers[0] == layers[1]
    for layer in layers:
        assert layer["sheet"] == "/static/" + relative
        assert layer["image_ref"] == "\\Npc\\动物\\041站立.Img"
        assert layer["image_digest"] == (
            "56e34d387eeec9e092af16d81cddb553544c06f8425f125a712ea4ce5b21ca48"
        )
        assert layer["source_digest"] == (
            "ef66d8a471148b583fb4b8e0ae94df418e861f6ff352a6860845925527df481e"
        )
        assert layer["frame_count"] == 80
        assert layer["source_frame_count"] == 80
        assert layer["trailing_frames"] == 0
        assert layer["directions"] == 8
        assert layer["frames_per_direction"] == 10
        assert layer["frame_width"] == 320
        assert layer["frame_height"] == 240
        assert layer["center_x"] == 159
        assert layer["center_y"] == 158
        assert layer["first_frame_offset_y_by_direction"] == [
            97,
            91,
            86,
            85,
            87,
            85,
            87,
            91,
        ]
        assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
        assert layer["frame_ms"] == 160


def test_animal041_stand_is_observed_before_death_fixture():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("# Arrange: spawn the canonical 杭州城红蝴蝶.")
    end = source.index('report["pet_detached_for_animal041_death"]', start)
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewactor " + ANIMAL041_TEMPLATE)')
    observation = flow.index('report["animal041_stand_consumer"]')

    # Assert
    assert preview < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/杭州城/红蝴蝶.chr'" in flow
    assert "t.source_hp>0" in flow
    assert "t.render_intent?.action==='站立'" in flow
    assert 'expected_sheet_id("animal041-stand-v2")' in flow
    assert 'EXPECTED_ASSETS["animal041-stand-v2"][1]' in flow
    assert "previewreward" not in flow
    assert "attacknow" not in flow
    assert "force" not in flow.lower()


def test_animal041_run_v2_is_bound_to_both_source_consumers_at_80ms():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_paths = [
        "/Char/动物/041.chr",
        "/char/地图/华东/杭州城/红蝴蝶.chr",
    ]

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal041-run-v2"]
    layers = [manifest["visuals"][path]["actions"]["跑步"] for path in consumer_paths]
    actual_hash = hashlib.sha256(
        (manifest_path.parent.parent / relative).read_bytes()
    ).hexdigest()

    # Assert
    assert relative == "enemies/sheets/bc8eb3c721ee95cdacb2.png"
    assert expected_hash == (
        "ddb815ad8716c1da8bf216fd5aa4e11ef3ae433a204068d2a9603b9a836c7e38"
    )
    assert actual_hash == expected_hash
    assert layers[0] == layers[1]
    for layer in layers:
        assert layer["sheet"] == "/static/" + relative
        assert layer["image_ref"] == "\\Npc\\动物\\041行走.Img"
        assert layer["image_digest"] == (
            "56e34d387eeec9e092af16d81cddb553544c06f8425f125a712ea4ce5b21ca48"
        )
        assert layer["source_digest"] == (
            "ef66d8a471148b583fb4b8e0ae94df418e861f6ff352a6860845925527df481e"
        )
        assert layer["frame_count"] == 80
        assert layer["source_frame_count"] == 80
        assert layer["trailing_frames"] == 0
        assert layer["directions"] == 8
        assert layer["frames_per_direction"] == 10
        assert layer["frame_width"] == 320
        assert layer["frame_height"] == 240
        assert layer["center_x"] == 159
        assert layer["center_y"] == 158
        assert layer["first_frame_offset_y_by_direction"] == [
            97,
            91,
            86,
            85,
            87,
            85,
            87,
            91,
        ]
        assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
        assert layer["frame_ms"] == 80


def test_animal041_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_paths = [
        "/Char/动物/041.chr",
        "/char/地图/华东/杭州城/红蝴蝶.chr",
    ]

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal041-death-v2"]
    layers = [manifest["visuals"][path]["actions"]["死亡"] for path in consumer_paths]

    # Assert
    assert module.ANIMAL041_TEMPLATE == "npc-template/npc-list/红蝴蝶"
    assert module.ANIMAL041_NAME == "红蝴蝶"
    assert relative == "enemies/sheets/918bef5c70b078e4aa90.png"
    assert expected_hash == (
        "94c53505ca5457e022cc7706067de59e81d5ed51064afd54a1581cc37f99ba30"
    )
    assert layers[0] == layers[1]
    for layer in layers:
        assert layer["sheet"] == "/static/" + relative
        assert layer["image_ref"] == "\\Npc\\动物\\041死亡.Img"
        assert layer["image_digest"] == (
            "68279d31de6afec2ef34ba7d41d060134f0729c49b8f439f96956540f0c8e9dc"
        )
        assert layer["source_digest"] == (
            "2653606f25b0a7794b5f8d41dec2d54fb50a06a46b578dfe5bce023ba6a16478"
        )
        assert layer["frame_count"] == 80
        assert layer["source_frame_count"] == 80
        assert layer["trailing_frames"] == 0
        assert layer["directions"] == 8
        assert layer["frames_per_direction"] == 10
        assert layer["frame_width"] == 320
        assert layer["frame_height"] == 240
        assert layer["center_x"] == 159
        assert layer["center_y"] == 158
        assert layer["first_frame_offset_y_by_direction"] == [
            97,
            99,
            101,
            107,
            111,
            107,
            100,
            99,
        ]
        assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
        assert layer["frame_ms"] == 80


def test_animal041_death_is_observed_through_a_natural_lethal_attack():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('report["pet_detached_for_animal041_death"]')
    end = source.index('report["pet_restored_after_animal041_death"]', start)
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewreward " + ANIMAL041_TEMPLATE)')
    attack = flow.index('json.dumps("attacknow " + NPC001_TARGET_ID)')
    observation = flow.index('report["animal041_death_consumer"]')

    # Assert
    assert preview < attack < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/杭州城/红蝴蝶.chr'" in flow
    assert "t.source_hp===1" in flow
    assert "t.source_hp===0" in flow
    assert "t.render_intent?.action==='死亡'" in flow
    assert 'expected_sheet_id("animal041-death-v2")' in flow
    assert 'EXPECTED_ASSETS["animal041-death-v2"][1]' in flow
    assert 'report["animal041_death_action"]["result"] == "killed"' in flow
    assert "force" not in flow.lower()


def test_animal042_attack_v2_is_bound_to_all_three_canonical_source_consumers():
    # Arrange: these three CHR identities independently refer to Animal042's
    # one original attack IMG. A changed source binding must fail closed.
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_paths = [
        "/char/任务/虾将.chr",
        "/char/地图/华东/太湖湖底/龙虾.chr",
        "/Char/地图/华中/洞庭湖底/龙虾妖.chr",
    ]

    # Act: read the actual installed manifest layers and complete PNG bytes.
    relative, expected_hash = module.EXPECTED_ASSETS["animal042-attack-v2"]
    layers = [manifest["visuals"][path]["actions"]["攻击"] for path in consumer_paths]
    installed_hash = hashlib.sha256(
        (manifest_path.parent.parent / relative).read_bytes()
    ).hexdigest()

    # Assert: both non-preview consumers retain the identical original action,
    # geometry and timing; no unproven neighboring action is upgraded here.
    assert module.ANIMAL042_TEMPLATE == "npc-template/npc-list/龙虾妖"
    assert module.ANIMAL042_NAME == "龙虾妖"
    assert module.ANIMAL042_CHR == consumer_paths[-1]
    assert relative == "enemies/sheets/39b95bf524ce33c81ca9.png"
    assert expected_hash == (
        "c02da3e270f4eabbb99a3f64600529ae3c2371336b16e828a36bf032b390850f"
    )
    assert installed_hash == expected_hash
    assert layers[0] == layers[1] == layers[2]
    for layer in layers:
        assert layer["sheet"] == "/static/" + relative
        assert layer["image_ref"] == "\\Npc\\动物\\042攻击.Img"
        assert layer["image_digest"] == (
            "b6b1a71e5f740b5c07c26c1659e229cd556f87d6dcef3e93415e815e088fa3d2"
        )
        assert layer["source_digest"] == (
            "64438fba6ca3434934b8febb51ba7849c94af3d586f160f257e9a0f15ab628a0"
        )
        assert layer["frame_count"] == layer["source_frame_count"] == 80
        assert layer["trailing_frames"] == 0
        assert layer["directions"] == 8
        assert layer["frames_per_direction"] == 10
        assert layer["frame_width"] == 320
        assert layer["frame_height"] == 240
        assert layer["center_x"] == 157
        assert layer["center_y"] == 155
        assert layer["frame_ms"] == 80


def test_animal042_attack_predicate_rejects_missing_or_wrong_sprite_actor():
    # Arrange: execute the exact browser predicate against a genuine-looking
    # actor and negative fixtures. A URL match alone must not pass the gate.
    if not shutil.which("node"):
        pytest.skip("Node.js is needed to execute the browser predicate")
    module = load_module()
    valid = {
        "name": module.ANIMAL042_NAME,
        "chr_file": module.ANIMAL042_CHR,
        "source_hp": 100,
        "has_sprite": True,
        "rendered_as": "sprite",
        "frame_url": "game.test/sprite/39b95bf524ce33c81ca9?d=3&f=2",
        "texture_url": "game.test/sheet/39b95bf524ce33c81ca9?asset-revision=3",
        "render_intent": {
            "action": "攻击",
            "requested_url": "https://game.test/sprite/39b95bf524ce33c81ca9?d=3&f=2",
        },
    }
    fixtures = [
        valid,
        None,
        {**valid, "has_sprite": False},
        {**valid, "rendered_as": "placeholder"},
        {**valid, "frame_url": "game.test/sprite/wrong?d=3&f=2"},
        {
            **valid,
            "texture_url": "game.test/sheet/be431e68076d22e92088?asset-revision=3",
        },
        {**valid, "source_hp": 0},
        {**valid, "name": "虾将"},
        {**valid, "chr_file": "/Char/动物/043.chr"},
        {**valid, "render_intent": {**valid["render_intent"], "action": "跑步"}},
        {
            **valid,
            "render_intent": {
                **valid["render_intent"],
                "requested_url": "https://game.test/sprite/wrong?d=3&f=2",
            },
        },
    ]
    script = (
        "const [condition,fixtures]=process.argv.slice(1);"
        "const check=new Function('t','return Boolean('+condition+');');"
        "process.stdout.write(JSON.stringify(JSON.parse(fixtures).map(check)));"
    )

    # Act
    completed = subprocess.run(
        [
            "node",
            "-e",
            script,
            module.animal042_attack_condition(),
            json.dumps(fixtures),
        ],
        capture_output=True,
        text=True,
        check=True,
    )

    # Assert
    assert json.loads(completed.stdout) == [True] + [False] * (len(fixtures) - 1)


def test_animal042_visibility_uses_source_relative_coordinates_and_frame_geometry():
    # Arrange: production projects entity coordinates relative to the player;
    # a negative screen_x is still visible after the 400px viewport offset.
    module = load_module()
    visible_actor = {"screen_x": -214, "screen_y": -13}
    offscreen_actor = {"screen_x": -700, "screen_y": -13}

    # Act
    visible = module.animal042_visible_frame(visible_actor)
    offscreen = module.animal042_visible_frame(offscreen_actor)

    # Assert
    assert visible == {
        "logical_center": [186.0, 287.0],
        "frame_bounds": [29.0, 132.0, 349.0, 372.0],
        "center_in_viewport": True,
        "frame_intersects_viewport": True,
    }
    assert offscreen["center_in_viewport"] is False
    assert offscreen["frame_intersects_viewport"] is False


def test_animal042_attack_matrix_uses_natural_combat_and_loaded_actor_gate():
    # Arrange: isolate the exact matrix stage, not a focused-only harness.
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("# Arrange: give the real server-owned pet")
    end = source.index("# Arrange: clear any selected actor", start)
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL042_TEMPLATE)')
    attack = flow.index('report["animal042_attack_consumer"]')
    dynamic = flow.index('report["animal042_attack_sheet"]')
    loaded = flow.index("browser.ready(expect_enemy=True)")

    # Assert: no action, direction, frame, or sprite URL is injected into the
    # game; dynamic bytes and loaded actor state are required for success.
    assert (
        flow.index("click_clear_ground(browser)") < preview < attack < dynamic < loaded
    )
    assert "animal042_attack_condition()" in flow
    assert 'EXPECTED_ASSETS["animal042-attack-v2"][1]' in flow
    assert "drawn_frame_parts.path == requested_frame_parts.path" in flow
    assert "drawn_frame_query[key] == animal042_attack_query[key]" in flow
    assert "loaded_texture_parts.path == (" in flow
    assert '"/sheet/" + expected_sheet_id("animal042-attack-v2")' in flow
    assert 'animal042_render["actors"]["loaded"]' in flow
    assert 'animal042_render["target"]["has_sprite"] is True' in flow
    assert 'animal042_render["target"]["rendered_as"] == "sprite"' in flow
    assert 'report["animal042_attack_visible_frame"]["center_in_viewport"]' in flow
    assert (
        'report["animal042_attack_visible_frame"]["frame_intersects_viewport"]' in flow
    )
    assert "for label, (relative, expected_hash) in EXPECTED_ASSETS.items():" in source
    assert "attacknow" not in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal039_attack_is_observed_through_natural_pet_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal039_fixture_ground = click_clear_ground(browser)")
    end = source.index('browser.pw("press", "s")', start)
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL039_TEMPLATE)')
    observation = flow.index('report["animal039_attack_consumer"]')

    # Assert
    assert click < preview < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/天目山/狂牛.chr'" in flow
    assert "t.source_hp>0" in flow
    assert "t.render_intent?.action==='攻击'" in flow
    assert 'expected_sheet_id("animal039-attack-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal039_run_is_observed_before_natural_pet_combat_attack():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal039_fixture_ground = click_clear_ground(browser)")
    end = source.index('report["animal039_attack_consumer"]', start)
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL039_TEMPLATE)')
    run = flow.index('report["animal039_run_consumer"]')

    # Assert
    assert click < preview < run
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/天目山/狂牛.chr'" in flow
    assert "t.source_hp>0" in flow
    assert "t.render_intent?.action==='跑步'" in flow
    assert 'expected_sheet_id("animal039-run-v2")' in flow
    assert 'EXPECTED_ASSETS["animal039-run-v2"][1]' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal039_death_is_observed_through_natural_player_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('report["pet_detached_for_animal039_death"]')
    end = source.index('report["pet_restored_after_animal039_death"]', start)
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewreward " + ANIMAL039_TEMPLATE)')
    attack = flow.index('json.dumps("attacknow " + NPC001_TARGET_ID)')
    killed = flow.index('report["animal039_death_action"]')
    corpse = flow.index('report["animal039_death_consumer"]')

    # Assert
    assert preview < attack < killed < corpse
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/天目山/狂牛.chr'" in flow
    assert "t.source_hp===1" in flow
    assert "t.source_hp===0" in flow
    assert '== "killed"' in flow
    assert "t.render_intent?.action==='死亡'" in flow
    assert 'expected_sheet_id("animal039-death-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal039_stand_is_observed_before_natural_player_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('json.dumps("previewreward " + ANIMAL039_TEMPLATE)')
    end = source.index('report["animal039_death_action"]', start)
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewreward " + ANIMAL039_TEMPLATE)')
    observation = flow.index('report["animal039_stand_consumer"]')
    attack = flow.index('json.dumps("attacknow " + NPC001_TARGET_ID)')

    # Assert
    assert preview < observation < attack
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/天目山/狂牛.chr'" in flow
    assert "t.source_hp===1" in flow
    assert "t.render_intent?.action==='站立'" in flow
    assert 'expected_sheet_id("animal039-stand-v2")' in flow
    assert 'EXPECTED_ASSETS["animal039-stand-v2"][1]' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_monster004_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/厉鬼.chr",
        "/char/任务/鬼魂.chr",
        "/char/地图/华东/武夷山秘道/暗灵恶骨.chr",
        "/Char/地图/华中/衡山山洞/黑暗骨魔.chr",
        "/Char/怪物/004.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["monster004-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.MONSTER004_TEMPLATE == "npc-template/npc-list/暗灵恶骨"
    assert module.MONSTER004_NAME == "暗灵恶骨"
    assert relative == "enemies/sheets/0bca9de4d2f017d51465.png"
    assert expected_hash == (
        "fd4bc354b4f54a84fef0bc9a5ff6ec9c0e21a1af737f0e1b4c1074ca5f0abc52"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\怪物\\004攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "23af6694a0a931d551908cb7852dabd93ca070f46a87762d1e933ab62f7475a1"
        for layer in layers
    )
    assert {layer["source_digest"] for layer in layers} == {
        "8c06a90855eb5c835962d8f01dd1023a4e1c5c7a0b631fd532d16b384ba75a1b",
        "4824775cb11116694c80eb16ca981f75a27197ab1cd770b6fcd8d126d99de5cc",
    }
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["source_frame_count"] == 80 for layer in layers)
    assert all(layer["trailing_frames"] == 0 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 320 for layer in layers)
    assert all(layer["frame_height"] == 240 for layer in layers)
    assert all(layer["center_x"] == 158 for layer in layers)
    assert all(layer["center_y"] == 159 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)
    assert all(
        layer["first_frame_offset_y_by_direction"] == [82, 79, 75, 74, 76, 76, 66, 72]
        for layer in layers
    )
    assert all(
        layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
        for layer in layers
    )


def test_monster004_attack_is_observed_through_natural_pet_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("monster004_fixture_ground = click_clear_ground(browser)")
    end = source.index('browser.pw("press", "s")', start)
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + MONSTER004_TEMPLATE)')
    observation = flow.index('report["monster004_attack_consumer"]')

    # Assert
    assert click < preview < observation
    assert (
        "t.chr_file?.toLowerCase()==='/char/地图/华东/武夷山秘道/暗灵恶骨.chr'" in flow
    )
    assert "t.source_hp>0" in flow
    assert "t.render_intent?.action==='攻击'" in flow
    assert 'expected_sheet_id("monster004-attack-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal038_attack_v2_is_bound_to_both_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_paths = [
        "/Char/动物/038.chr",
        "/char/地图/华东/桃花岛/刺猬.chr",
    ]

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal038-attack-v2"]
    layers = [manifest["visuals"][path]["actions"]["攻击"] for path in consumer_paths]

    # Assert
    assert module.ANIMAL038_TEMPLATE == "npc-template/npc-list/刺猬"
    assert module.ANIMAL038_NAME == "刺猬"
    assert relative == "enemies/sheets/fda24c80e27c2a9b3ef7.png"
    assert expected_hash == (
        "6711775d9bb6587e91480a59d1b1ee3cb100d83cc89de0a7d35aa916fbb894dd"
    )
    assert layers[0] == layers[1]
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\038攻击.Img"
    assert layer["image_digest"] == (
        "6e08b9ba3c560eb72a1c705dbe9bfb3b03b2defada85791653c2fcb74da29f9f"
    )
    assert layer["source_digest"] == (
        "2f545f93791621a840924b96278f49f21371be30305195c0a29f208f8f6bc4e6"
    )
    assert layer["frame_count"] == 72
    assert layer["source_frame_count"] == 72
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 9
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 120
    assert layer["center_y"] == 112
    assert layer["first_frame_offset_y_by_direction"] == [
        90,
        90,
        90,
        88,
        87,
        88,
        90,
        90,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal038_partial_stand_v2_is_bound_to_both_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_paths = [
        "/Char/动物/038.chr",
        "/char/地图/华东/桃花岛/刺猬.chr",
    ]

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "animal038-stand-v2-with-original-direction"
    ]
    layers = [manifest["visuals"][path]["actions"]["站立"] for path in consumer_paths]

    # Assert
    assert relative == "enemies/sheets/f8c589a9f6a495b683a5.png"
    assert expected_hash == (
        "098a7b6757970b2b559297c5a30d9b5461aa3050084feed60f03ef1eda5da173"
    )
    assert layers[0] == layers[1]
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\038站立.Img"
    assert layer["image_digest"] == (
        "a9f7e47f9a9b914bf068540c520c0a18096b40d00978bfce8920ff0e4e2dd801"
    )
    assert layer["source_digest"] == (
        "4a95bec0fc9057b1684f9188ef462ed5be309a6bb3b9f249b13ca364b9f893f9"
    )
    assert layer["frame_count"] == 72
    assert layer["source_frame_count"] == 72
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 9
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 120
    assert layer["center_y"] == 112
    assert layer["first_frame_offset_y_by_direction"] == [
        90,
        90,
        90,
        88,
        87,
        88,
        90,
        90,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 160


def test_animal038_death_v2_is_bound_to_both_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_paths = [
        "/Char/动物/038.chr",
        "/char/地图/华东/桃花岛/刺猬.chr",
    ]

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal038-death-v2"]
    layers = [manifest["visuals"][path]["actions"]["死亡"] for path in consumer_paths]

    # Assert
    assert relative == "enemies/sheets/4ecf87c9d2a82fb35a5b.png"
    assert expected_hash == (
        "e7e289a23fdde8a7c27304e16dd58c8d8b3bd15eab649906a5fa0f085f87cf7c"
    )
    assert layers[0] == layers[1]
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\038死亡.Img"
    assert layer["image_digest"] == (
        "afa4cb542f9aaa069bac3f3f5ce6112b6abbe30e08699591bc47106e9ef1feb6"
    )
    assert layer["source_digest"] == (
        "24abb6d261251432e28171ea4781809b8cf9dc78c0f9eb13ccbd914ff2884536"
    )
    assert layer["frame_count"] == 72
    assert layer["source_frame_count"] == 72
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 9
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 120
    assert layer["center_y"] == 112
    assert layer["first_frame_offset_y_by_direction"] == [
        90,
        90,
        90,
        88,
        87,
        88,
        90,
        90,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal038_attack_is_observed_through_natural_pet_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index(
        "# Arrange: run the new target only after the existing actor matrix"
    )
    end = source.index('browser.pw("press", "s")', start)
    flow = source[start:end]

    # Act
    restore = flow.index("restore_starter_pet(browser, owner, pet_transfer)")
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL038_TEMPLATE)')
    observation = flow.index('report["animal038_attack_consumer"]')

    # Assert
    assert restore < click < preview < observation
    assert 'report["pet_restored_for_animal038_attack"] = True' in flow
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/桃花岛/刺猬.chr'" in flow
    assert "render_intent?.action==='攻击'" in flow
    assert 'expected_sheet_id("animal038-attack-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal038_run_is_observed_before_natural_pet_combat_attack():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index(
        "# Arrange: run the new target only after the existing actor matrix"
    )
    end = source.index('report["animal038_attack_sheet"]', start)
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL038_TEMPLATE)')
    run = flow.index('report["animal038_run_consumer"]')
    attack = flow.index('report["animal038_attack_consumer"]')

    # Assert
    assert preview < run < attack
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/桃花岛/刺猬.chr'" in flow
    assert "t.render_intent?.action==='跑步'" in flow
    assert 'expected_sheet_id("animal038-run-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal038_stand_is_observed_through_natural_reward_fixture():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('report["pet_detached_for_animal038_death"]')
    end = source.index("arranged_animal038_death = browser.ev", start)
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewreward " + ANIMAL038_TEMPLATE)')
    observation = flow.index(
        'expected_sheet_id("animal038-stand-v2-with-original-direction")'
    )

    # Assert
    assert preview < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华东/桃花岛/刺猬.chr'" in flow
    assert "t.source_hp===1" in flow
    assert "t.render_intent?.action==='站立'" in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal036_run_v2_is_bound_to_both_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_paths = [
        "/char/动物/036.chr",
        "/Char/地图/华中/武陵源/野蝎子.chr",
    ]

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal036-run-v2"]
    layers = [manifest["visuals"][path]["actions"]["跑步"] for path in consumer_paths]

    # Assert
    assert module.ANIMAL036_TEMPLATE == "npc-template/npc-list/野蝎子"
    assert module.ANIMAL036_NAME == "野蝎子"
    assert relative == "enemies/sheets/54fd562dbb929576168a.png"
    assert expected_hash == (
        "fb77073a6ed98831fc8aa1e5d40ae7210931dd04cfcb7bceebc2513f3b949102"
    )
    assert layers[0] == layers[1]
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\036行走.Img"
    assert layer["image_digest"] == (
        "bf136d8080ae094d0fd3e9982c7c08744a65e0ad547f6c066ba7a91a7fb7ef34"
    )
    assert layer["source_digest"] == (
        "b0e6d80a4764a107cd2a150ce9433ce16e194fed7ca404bb70fa860b820bb9b1"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 126
    assert layer["center_y"] == 100
    assert layer["first_frame_offset_y_by_direction"] == [
        73,
        76,
        83,
        88,
        88,
        89,
        83,
        76,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal036_run_is_observed_before_attack_through_natural_pet_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal036_fixture_ground = click_clear_ground(browser)")
    end = source.index('report["pet_detached_for_animal036_death"]', start)
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL036_TEMPLATE)')
    run_observation = flow.index('report["animal036_run_consumer"]')
    attack_observation = flow.index('report["animal036_attack_consumer"]')

    # Assert
    assert click < preview < run_observation < attack_observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华中/武陵源/野蝎子.chr'" in flow
    assert "t.render_intent?.action==='跑步'" in flow
    assert 'expected_sheet_id("animal036-run-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal036_death_v2_is_bound_to_both_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumer_paths = [
        "/char/动物/036.chr",
        "/Char/地图/华中/武陵源/野蝎子.chr",
    ]

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal036-death-v2"]
    layers = [manifest["visuals"][path]["actions"]["死亡"] for path in consumer_paths]

    # Assert
    assert module.ANIMAL036_TEMPLATE == "npc-template/npc-list/野蝎子"
    assert module.ANIMAL036_NAME == "野蝎子"
    assert relative == "enemies/sheets/a0230b2c0c6d4e920845.png"
    assert expected_hash == (
        "008376eec6197502dcf8d5ad9e3bed6cf4782b609a30171fc01d7e59ca0e26bf"
    )
    assert layers[0] == layers[1]
    layer = layers[0]
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\036死亡.Img"
    assert layer["image_digest"] == (
        "623bb90814b9e77410128477bcf62f55e6995003182998b4327de3e4082c88b5"
    )
    assert layer["source_digest"] == (
        "bba0c288c3793d59f82c6e7bafbb0c550ce8f8b63b116b50eab1b09fcc233ce9"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 126
    assert layer["center_y"] == 100
    assert layer["first_frame_offset_y_by_direction"] == [
        68,
        72,
        80,
        82,
        85,
        87,
        80,
        72,
    ]
    assert layer["quad_offsets"] == [[0, -5], [-10, 0], [0, 5], [10, 0]]
    assert layer["frame_ms"] == 80


def test_animal036_death_is_observed_through_natural_player_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index('report["pet_detached_for_animal036_death"]')
    end = source.index(
        "# Arrange: after the independent death assertion, replace the actor",
        start,
    )
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewreward " + ANIMAL036_TEMPLATE)')
    attack = flow.index('json.dumps("attacknow " + NPC001_TARGET_ID)')
    observation = flow.index('report["animal036_death_consumer"]')

    # Assert
    assert preview < attack < observation
    assert "t.chr_file?.toLowerCase()==='/char/地图/华中/武陵源/野蝎子.chr'" in flow
    assert "t.source_hp===1" in flow
    assert "t.source_hp===0" in flow
    assert "t.render_intent?.action==='死亡'" in flow
    assert 'expected_sheet_id("animal036-death-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal033_run_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal033-run-v2"]
    layer = manifest["visuals"]["/Char/动物/033.chr"]["actions"]["跑步"]

    # Assert
    assert relative == "enemies/sheets/ee3ace192bc9fcf30c3f.png"
    assert expected_hash == (
        "95a1515f7d2cb5fd51f2fbe7db9214f1496d082f5abc1b7c40e41ed4fc12e823"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\033行走.Img"
    assert layer["image_digest"] == (
        "a043d6890363d5b9d21fe92885b3e5d12f8c6dafabf655775fa151ebbfbd742c"
    )
    assert layer["source_digest"] == (
        "98e600415820f4e8a3978ed59de9fd6258ea759eef95e74b56534e5da5422a22"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 120
    assert layer["center_y"] == 127
    assert layer["first_frame_offset_y_by_direction"] == [
        68,
        67,
        62,
        58,
        51,
        54,
        62,
        67,
    ]
    assert layer["frame_ms"] == 80


def test_animal033_death_v2_is_bound_to_the_canonical_consumer():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal033-death-v2"]
    layer = manifest["visuals"]["/Char/动物/033.chr"]["actions"]["死亡"]

    # Assert
    assert relative == "enemies/sheets/03b8dbd56d83dff7e241.png"
    assert expected_hash == (
        "b9a1771adb6a867510478714f0b616a1e8edfc522c761a854ce60e04f41cd181"
    )
    assert layer["sheet"] == "/static/" + relative
    assert layer["image_ref"] == "\\Npc\\动物\\033死亡.Img"
    assert layer["image_digest"] == (
        "691e78d539814b12e0216e9949967f315ecad2a1e0bc6264d902b0db3b186882"
    )
    assert layer["source_digest"] == (
        "22dbc374ad021bfc2adfe707199e3c9431115280db9780007f3b27024bef3dd6"
    )
    assert layer["frame_count"] == 80
    assert layer["source_frame_count"] == 80
    assert layer["trailing_frames"] == 0
    assert layer["directions"] == 8
    assert layer["frames_per_direction"] == 10
    assert layer["frame_width"] == 240
    assert layer["frame_height"] == 180
    assert layer["center_x"] == 120
    assert layer["center_y"] == 127
    assert layer["first_frame_offset_y_by_direction"] == [
        71,
        69,
        63,
        58,
        54,
        56,
        61,
        67,
    ]
    assert layer["frame_ms"] == 80


def test_animal033_death_is_observed_through_natural_player_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index(
        "# Arrange: detach the starter pet so only the player's authoritative"
    )
    end = source.index(
        "# Arrange: after the independent death assertion, replace the actor",
        start,
    )
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewreward " + ANIMAL033_TEMPLATE)')
    attack = flow.index('json.dumps("attacknow " + NPC001_TARGET_ID)')
    observation = flow.index('report["animal033_death_consumer"]')

    # Assert
    assert preview < attack < observation
    assert "t.chr_file?.toLowerCase()==='/char/动物/033.chr'" in flow
    assert "render_intent?.action==='死亡'" in flow
    assert "source_hp===1" in flow
    assert "source_hp===0" in flow
    assert 'expected_sheet_id("animal033-death-v2")' in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal032_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/动物/032.chr",
        "/char/地图/华东/武夷山/竹叶青.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal032-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/d334e7bffe6302c3b859.png"
    assert expected_hash == (
        "75ac9dcc0eb494d012200aeb7e935b059c088d299c01c7d7cb0e7ad8346fa201"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\032站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "15787eb81062c4446472dcd7f67638b0183d9415c8e376738de09ca8cc8fa6d5"
        for layer in layers
    )
    assert all(
        layer["source_digest"]
        == "3437bda60d93cb7db14986d4ac4b1a76546dddb74bfe1f0a96158ce4d3ef9ec6"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["source_frame_count"] == 80 for layer in layers)
    assert all(layer["trailing_frames"] == 0 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 320 for layer in layers)
    assert all(layer["frame_height"] == 240 for layer in layers)
    assert all(layer["center_x"] == 162 for layer in layers)
    assert all(layer["center_y"] == 156 for layer in layers)
    assert all(
        layer["first_frame_offset_y_by_direction"]
        == [119, 118, 116, 114, 113, 115, 118, 120]
        for layer in layers
    )
    assert all(layer["frame_ms"] == 160 for layer in layers)


def test_animal032_stand_is_observed_before_natural_player_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index(
        "# Arrange: detach the starter pet before replacing the combat bamboo"
    )
    end = source.index(
        "# Arrange: after the independent death assertion, replace the actor",
        start,
    )
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewreward " + ANIMAL032_TEMPLATE)')
    observation = flow.index('report["animal032_stand_sheet"]')
    attack = flow.index('json.dumps("attacknow " + NPC001_TARGET_ID)')

    # Assert
    assert preview < observation < attack
    assert 'expected_sheet_id("animal032-stand-v2")' in flow
    assert "source_hp===1" in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal032_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/Char/动物/032.chr",
        "/char/地图/华东/武夷山/竹叶青.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal032-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert relative == "enemies/sheets/06b43bdc6eb0b32706ce.png"
    assert expected_hash == (
        "43b0223eb68e0e348975c6ac1ab494aef59a2b84936c808ce487d7b7c33b1040"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\032死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "1911ca70206ff7f278acf5bb54feda7eb1c1495c6ba2085765817783521c1efe"
        for layer in layers
    )
    assert all(
        layer["source_digest"]
        == "2656f1e8958bfc4d9f2cf96645063a0cb255e6bea515facff159ed008261a968"
        for layer in layers
    )
    assert all(layer["frame_count"] == 40 for layer in layers)
    assert all(layer["source_frame_count"] == 40 for layer in layers)
    assert all(layer["trailing_frames"] == 0 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 5 for layer in layers)
    assert all(layer["frame_width"] == 320 for layer in layers)
    assert all(layer["frame_height"] == 240 for layer in layers)
    assert all(layer["center_x"] == 159 for layer in layers)
    assert all(layer["center_y"] == 156 for layer in layers)
    assert all(
        layer["first_frame_offset_y_by_direction"]
        == [132, 126, 115, 104, 102, 110, 122, 131]
        for layer in layers
    )
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal032_death_is_observed_through_natural_player_combat():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index(
        "# Arrange: detach the starter pet before replacing the combat bamboo"
    )
    end = source.index(
        "# Arrange: after the independent death assertion, replace the actor",
        start,
    )
    flow = source[start:end]

    # Act
    preview = flow.index('json.dumps("previewreward " + ANIMAL032_TEMPLATE)')
    attack = flow.index('json.dumps("attacknow " + NPC001_TARGET_ID)')
    observation = flow.index('report["animal032_death_consumer"]')

    # Assert
    assert preview < attack < observation
    assert "render_intent?.action==='死亡'" in flow
    assert "source_hp===1" in flow
    assert "source_hp===0" in flow
    assert 'xlqy_cmd("walk' not in flow
    assert "force" not in flow.lower()


def test_animal031_combat_fixture_relocates_through_verified_ground_input():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal031_fixture_ground = click_clear_ground(browser)")
    end = source.index('report["animal031_attack_consumer"]', start)
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL031_TEMPLATE)')

    # Assert
    assert click < preview
    assert 'report["animal031_fixture_ground"]' in flow
    assert "browser.wait(" in flow
    assert 'xlqy_cmd("walk' not in flow


def test_animal031_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/白特.chr",
        "/Char/动物/031.chr",
        "/char/地图/华东/武夷山/蝮蛇.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal031-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert module.ANIMAL031_TEMPLATE == "npc-template/npc-list/蝮蛇"
    assert module.ANIMAL031_NAME == "蝮蛇"
    assert relative == "enemies/sheets/a319e761c28a91006615.png"
    assert expected_hash == (
        "2a35bdd83ea47af0ef3d2342dc185f4fc1d6b916f9a7585a170a2ed81d22986c"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\031站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "2679eef225e8e1a487e3b5d22a8644fa909356f1da84933ce18d421933b3fa8a"
        for layer in layers
    )
    assert [layer["source_digest"] for layer in layers] == [
        "ae1a0022dc43e8a0a1737ece904d8f4b04a0917e5ed03a3ff3b5f946a9a35762",
        "855fdcf920cfd2cd496b50169999dade1c43500f66efe14aba99b10ea14bb344",
        "ae1a0022dc43e8a0a1737ece904d8f4b04a0917e5ed03a3ff3b5f946a9a35762",
    ]
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["source_frame_count"] == 80 for layer in layers)
    assert all(layer["trailing_frames"] == 0 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 320 for layer in layers)
    assert all(layer["frame_height"] == 240 for layer in layers)
    assert all(layer["center_x"] == 161 for layer in layers)
    assert all(layer["center_y"] == 152 for layer in layers)
    assert all(
        layer["first_frame_offset_y_by_direction"]
        == [124, 135, 125, 112, 106, 112, 125, 123]
        for layer in layers
    )
    assert all(layer["frame_ms"] == 160 for layer in layers)


def test_animal031_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/白特.chr",
        "/Char/动物/031.chr",
        "/char/地图/华东/武夷山/蝮蛇.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal031-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert module.ANIMAL031_TEMPLATE == "npc-template/npc-list/蝮蛇"
    assert module.ANIMAL031_NAME == "蝮蛇"
    assert relative == "enemies/sheets/ab0689223bd1448d0469.png"
    assert expected_hash == (
        "1e012deb7f1694e27c9086188f443ba348fe20213d9ac1619e1a1e0e4322afe2"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\031行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "3ff68fe2d63167aca30a91557f7c41caa09a0d9845653da1019eadd4191bde2a"
        for layer in layers
    )
    assert [layer["source_digest"] for layer in layers] == [
        "0ee083478c68dcb196ee0201f89e77734a89165b1d034862017fad2d52b6252d",
        "02a6453ddf6949abc90fbe866186d7c108a8f727e6265433fa0bf67f333477c2",
        "0ee083478c68dcb196ee0201f89e77734a89165b1d034862017fad2d52b6252d",
    ]
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["source_frame_count"] == 80 for layer in layers)
    assert all(layer["trailing_frames"] == 0 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 320 for layer in layers)
    assert all(layer["frame_height"] == 240 for layer in layers)
    assert all(layer["center_x"] == 158 for layer in layers)
    assert all(layer["center_y"] == 152 for layer in layers)
    assert all(
        layer["first_frame_offset_y_by_direction"]
        == [98, 105, 128, 107, 103, 118, 144, 118]
        for layer in layers
    )
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_animal005_combat_fixture_relocates_through_verified_ground_input():
    # Arrange
    module = load_module()
    source = inspect.getsource(module.main)
    start = source.index("animal005_fixture_ground = click_clear_ground(browser)")
    end = source.index('report["animal005_run_consumer"]', start)
    flow = source[start:end]

    # Act
    click = flow.index("click_clear_ground(browser)")
    preview = flow.index('json.dumps("previewpetcombat " + ANIMAL005_TEMPLATE)')

    # Assert
    assert click < preview
    assert 'report["animal005_fixture_ground"]' in flow
    assert "browser.wait(" in flow
    assert 'xlqy_cmd("walk' not in flow


def test_animal031_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/任务/白特.chr",
        "/Char/动物/031.chr",
        "/char/地图/华东/武夷山/蝮蛇.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["animal031-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert module.ANIMAL031_TEMPLATE == "npc-template/npc-list/蝮蛇"
    assert module.ANIMAL031_NAME == "蝮蛇"
    assert relative == "enemies/sheets/c2e66a853830e20e8fee.png"
    assert expected_hash == (
        "0c22a77e9393b7acc4d35a9f721c54cda80ebecb51a22cfeb060d3610af64549"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\动物\\031死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "91825c1d16050f1aa805e3d9608dd88dbe04aead1bcfe57c380ba97c90b28513"
        for layer in layers
    )
    assert [layer["source_digest"] for layer in layers] == [
        "a7e8aeef7c183e24794c9892156cc409773352785967b43de97f269fda4e87b8",
        "732777bfaeb774831352ad3976ff4b1cdf89ece079b9d5da11eb509086b8f534",
        "a7e8aeef7c183e24794c9892156cc409773352785967b43de97f269fda4e87b8",
    ]
    assert all(layer["frame_count"] == 48 for layer in layers)
    assert all(layer["source_frame_count"] == 48 for layer in layers)
    assert all(layer["trailing_frames"] == 0 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 6 for layer in layers)
    assert all(layer["frame_width"] == 320 for layer in layers)
    assert all(layer["frame_height"] == 240 for layer in layers)
    assert all(layer["center_x"] == 165 for layer in layers)
    assert all(layer["center_y"] == 153 for layer in layers)
    assert all(
        layer["first_frame_offset_y_by_direction"]
        == [116, 113, 115, 100, 94, 102, 120, 134]
        for layer in layers
    )
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_monster001_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/武夷山秘道/拾骨骷髅.chr",
        "/Char/怪物/001.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["monster001-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert module.MONSTER001_TEMPLATE == "npc-template/npc-list/拾骨骷髅"
    assert module.MONSTER001_NAME == "拾骨骷髅"
    assert relative == "enemies/sheets/c78b02ba6aabaafb64b9.png"
    assert expected_hash == (
        "50ec7ce963c6ba761b8605b2713aa084ec5cc9923b649dc792202320028a00f5"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\怪物\\001站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "ad2530b251a9384edba84c50d325fd29dcb7d2b16da985e3baf9a207370ca674"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_monster001_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/武夷山秘道/拾骨骷髅.chr",
        "/Char/怪物/001.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["monster001-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert module.MONSTER001_TEMPLATE == "npc-template/npc-list/拾骨骷髅"
    assert module.MONSTER001_NAME == "拾骨骷髅"
    assert relative == "enemies/sheets/431a628af850cc231516.png"
    assert expected_hash == (
        "ab3f1b9ead9f4894a2b08df78b83d8ce2ffe2829eb73b581b46b5d1b282eeccd"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\怪物\\001行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "fcaf61ab64c48c065a61e183591e5095fc3b676707f5c926e3ef0b2db7fd10aa"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_monster001_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/武夷山秘道/拾骨骷髅.chr",
        "/Char/怪物/001.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["monster001-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.MONSTER001_TEMPLATE == "npc-template/npc-list/拾骨骷髅"
    assert module.MONSTER001_NAME == "拾骨骷髅"
    assert relative == "enemies/sheets/4bbc81eaab598211859f.png"
    assert expected_hash == (
        "a32ff91452c2e856bc1d78cef56e18bb52956edad80721913e1076897b1dc378"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\怪物\\001攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "c95ce4f38e20f8e438efab29e4f197fc1cc3369809e7fed02e1f1fceb35407b2"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_monster001_partial_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/武夷山秘道/拾骨骷髅.chr",
        "/Char/怪物/001.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "monster001-death-v2-with-original-direction"
    ]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert module.MONSTER001_TEMPLATE == "npc-template/npc-list/拾骨骷髅"
    assert module.MONSTER001_NAME == "拾骨骷髅"
    assert relative == "enemies/sheets/a09a1d262b6a831c355d.png"
    assert expected_hash == (
        "05e861a187dd65d6272bc11ecfb11eae5fc737b2a537c4e495967ea595e5370b"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\怪物\\001死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "9cad52d4c0e0912e9bba84c2349dd746ea0ebc25ac9f3a5496a1a2caefa68ef2"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_monster002_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/武夷山秘道/流星骷髅.chr",
        "/Char/怪物/002.chr",
        "/char/活动/木3.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["monster002-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.MONSTER002_TEMPLATE == "npc-template/npc-list/流星骷髅"
    assert module.MONSTER002_NAME == "流星骷髅"
    assert relative == "enemies/sheets/45f4491e81b70cfb2446.png"
    assert expected_hash == (
        "6752c0db666709fb1885bfc93c9eb9d1e80dd24d9d5fb87673fc20d5cbe14be5"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\怪物\\002攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "09ae75b3998752a3711a189381b46a80885ceb7bf6895ebb0482af8d15e71cb6"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_monster002_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/武夷山秘道/流星骷髅.chr",
        "/Char/怪物/002.chr",
        "/char/活动/木3.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["monster002-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert module.MONSTER002_TEMPLATE == "npc-template/npc-list/流星骷髅"
    assert module.MONSTER002_NAME == "流星骷髅"
    assert relative == "enemies/sheets/45329403a06a726e9946.png"
    assert expected_hash == (
        "6403a4ac9650dddf254ec0563ae3fe9a0d5b29c7c4b5bd1f69ea3fa19afa0c3b"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\怪物\\002站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "1654c1f6ae0d849c7a7c2aec217e906d061489fba0b2d7a4e448424751c9ff00"
        for layer in layers
    )
    assert all(layer["frame_count"] == 88 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 11 for layer in layers)


def test_monster002_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/武夷山秘道/流星骷髅.chr",
        "/Char/怪物/002.chr",
        "/char/活动/木3.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["monster002-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert module.MONSTER002_TEMPLATE == "npc-template/npc-list/流星骷髅"
    assert module.MONSTER002_NAME == "流星骷髅"
    assert relative == "enemies/sheets/1e1ba4c13355d58fc61a.png"
    assert expected_hash == (
        "1ac5a038af97ff37e3b70828b9334d95aeaa39aaf19c50c97f844f668f03cecb"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\怪物\\002行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "9ed98c5cc75a5f5652f297cdfe3a36953d5dcbe1b19f3b04ec48b55b2160fe34"
        for layer in layers
    )
    assert all(layer["frame_count"] == 88 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 11 for layer in layers)


def test_monster002_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/武夷山秘道/流星骷髅.chr",
        "/Char/怪物/002.chr",
        "/char/活动/木3.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["monster002-death-v2"]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert module.MONSTER002_TEMPLATE == "npc-template/npc-list/流星骷髅"
    assert module.MONSTER002_NAME == "流星骷髅"
    assert relative == "enemies/sheets/c48993bed13e6468c322.png"
    assert expected_hash == (
        "d6f0cf7d38ce31d6bac6adfd67f00e54e1b2e0dc5e4cfe32701cdaf26f42eb8f"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\怪物\\002死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "ca725c9982e1f34daf4971fa87c98aaf8c6a2a4525635cd260a72e98817bfd2e"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)


def test_monster003_run_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/武夷山秘道/鬼火骷髅.chr",
        "/Char/怪物/003.chr",
        "/char/活动/野5.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["monster003-run-v2"]
    layers = [manifest["visuals"][visual]["actions"]["跑步"] for visual in consumers]

    # Assert
    assert module.MONSTER003_TEMPLATE == "npc-template/npc-list/鬼火骷髅"
    assert module.MONSTER003_NAME == "鬼火骷髅"
    assert relative == "enemies/sheets/40f7bb178d2d7ab2d68b.png"
    assert expected_hash == (
        "8229a1f6885ddbce305165198a6d45a7b8fc1743599d51e5c0a1bdca22e2ff40"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\怪物\\003行走.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "05fd370e6fea9e641d28f220a9cf835eeff4f7d87af426791d3109c5c666e87c"
        for layer in layers
    )
    assert all(layer["frame_count"] == 72 for layer in layers)
    assert all(layer["source_frame_count"] == 72 for layer in layers)
    assert all(layer["trailing_frames"] == 0 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 9 for layer in layers)
    assert all(layer["frame_width"] == 320 for layer in layers)
    assert all(layer["frame_height"] == 240 for layer in layers)
    assert all(layer["center_x"] == 158 for layer in layers)
    assert all(layer["center_y"] == 159 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)
    assert all(
        layer["first_frame_offset_y_by_direction"] == [98, 96, 87, 75, 69, 74, 86, 95]
        for layer in layers
    )


def test_monster003_attack_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/武夷山秘道/鬼火骷髅.chr",
        "/Char/怪物/003.chr",
        "/char/活动/野5.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["monster003-attack-v2"]
    layers = [manifest["visuals"][visual]["actions"]["攻击"] for visual in consumers]

    # Assert
    assert module.MONSTER003_TEMPLATE == "npc-template/npc-list/鬼火骷髅"
    assert module.MONSTER003_NAME == "鬼火骷髅"
    assert relative == "enemies/sheets/b80431fc429ef1c26776.png"
    assert expected_hash == (
        "0f5c43ebb1a4935ab9d3d2fc32ead8588c4e261de8e9de679d0872b7053b5249"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\怪物\\003攻击.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "684a269b26fb2d93a8cfa7275cb720d45163aa3094ed182c2ac8d2867c010046"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 320 for layer in layers)
    assert all(layer["frame_height"] == 240 for layer in layers)
    assert all(layer["center_x"] == 158 for layer in layers)
    assert all(layer["center_y"] == 159 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_monster003_stand_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/武夷山秘道/鬼火骷髅.chr",
        "/Char/怪物/003.chr",
        "/char/活动/野5.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["monster003-stand-v2"]
    layers = [manifest["visuals"][visual]["actions"]["站立"] for visual in consumers]

    # Assert
    assert module.MONSTER003_TEMPLATE == "npc-template/npc-list/鬼火骷髅"
    assert module.MONSTER003_NAME == "鬼火骷髅"
    assert relative == "enemies/sheets/d16ada2c05dfb8b116cd.png"
    assert expected_hash == (
        "b481f19552bcca23faa3ef84b14f6e5520e8c20dfc1981884bef67d57b059a59"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\怪物\\003站立.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "14ad8cac0a72c93241c0a70069c4f0c390f5f52fe168e710a7fe45109d83abf8"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 320 for layer in layers)
    assert all(layer["frame_height"] == 240 for layer in layers)
    assert all(layer["center_x"] == 158 for layer in layers)
    assert all(layer["center_y"] == 159 for layer in layers)
    assert all(layer["frame_ms"] == 160 for layer in layers)


def test_monster003_death_v2_is_bound_to_all_canonical_consumers():
    # Arrange
    module = load_module()
    manifest_path = Path(__file__).parents[2] / "assets/enemies/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    consumers = (
        "/char/地图/华东/武夷山秘道/鬼火骷髅.chr",
        "/Char/怪物/003.chr",
        "/char/活动/野5.chr",
    )

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "monster003-death-v2-with-original-direction"
    ]
    layers = [manifest["visuals"][visual]["actions"]["死亡"] for visual in consumers]

    # Assert
    assert module.MONSTER003_TEMPLATE == "npc-template/npc-list/鬼火骷髅"
    assert module.MONSTER003_NAME == "鬼火骷髅"
    assert relative == "enemies/sheets/4a4432bb0e5ab28ccbd7.png"
    assert expected_hash == (
        "f44a02efee2dc10442e2289eb82661e5f09dbea45c9b970b6bedf8dde9469a41"
    )
    assert all(layer["sheet"] == "/static/" + relative for layer in layers)
    assert all(layer["image_ref"] == "\\Npc\\怪物\\003死亡.Img" for layer in layers)
    assert all(
        layer["image_digest"]
        == "e9119407f91e4e21f644b8ea631b8129086dd6b345a8badaf295165e8fbdecda"
        for layer in layers
    )
    assert all(layer["frame_count"] == 80 for layer in layers)
    assert all(layer["directions"] == 8 for layer in layers)
    assert all(layer["frames_per_direction"] == 10 for layer in layers)
    assert all(layer["frame_width"] == 320 for layer in layers)
    assert all(layer["frame_height"] == 240 for layer in layers)
    assert all(layer["center_x"] == 158 for layer in layers)
    assert all(layer["center_y"] == 159 for layer in layers)
    assert all(layer["frame_ms"] == 80 for layer in layers)


def test_starter_pet_transfer_plan_uses_first_empty_bag_slot():
    # Arrange
    module = load_module()
    inventory = {
        "cursor": None,
        "equip": [
            {"index": 9, "name": "雪刃虎", "definition_id": "item/pet/snow-tiger"}
        ],
        "bag": [{"index": index} for index in range(4)],
    }

    # Act
    pet, bag_slot = module.starter_pet_transfer_plan(inventory)

    # Assert
    assert pet["definition_id"] == "item/pet/snow-tiger"
    assert bag_slot == 4


def test_starter_pet_transfer_plan_rejects_a_nonempty_cursor():
    # Arrange
    module = load_module()
    inventory = {
        "cursor": {"definition_id": "item/held"},
        "equip": [
            {"index": 9, "name": "雪刃虎", "definition_id": "item/pet/snow-tiger"}
        ],
        "bag": [],
    }

    # Act / Assert
    try:
        module.starter_pet_transfer_plan(inventory)
    except ValueError as error:
        assert str(error) == "inventory cursor must be empty before pet transfer"
    else:
        raise AssertionError("nonempty cursor must reject reversible pet removal")


def test_starter_pet_transfer_plan_rejects_a_full_bag():
    # Arrange
    module = load_module()
    inventory = {
        "cursor": None,
        "equip": [
            {"index": 9, "name": "雪刃虎", "definition_id": "item/pet/snow-tiger"}
        ],
        "bag": [{"index": 0}, {"index": 1}],
    }

    # Act / Assert
    try:
        module.starter_pet_transfer_plan(inventory, bag_capacity=2)
    except ValueError as error:
        assert str(error) == "starter inventory has no reversible empty bag slot"
    else:
        raise AssertionError("full bag must reject reversible pet removal")


def test_window_retries_a_lost_real_pointer_click_without_mutating_state():
    # Arrange: Chrome delivered the first hover but lost its adjacent click.
    module = load_module()

    class FlakyWindowBrowser:
        def __init__(self):
            self.open = True
            self.clicks = []
            self.waits = []

        def ev(self, expression):
            if expression == "JSON.parse(window.xlqy_ui_state()).open":
                return ["Inventory"] if self.open else []
            assert expression == module.WINDOW_FRAME_SETTLE_JS
            return True

        def click(self, control):
            self.clicks.append(control)
            if len(self.clicks) == 2:
                self.open = False

        def wait(self, expression):
            self.waits.append(expression)
            assert self.open is False

    browser = FlakyWindowBrowser()

    # Act
    module.window(browser, "Inventory", "window.Inventory.close", False)

    # Assert: both attempts used the real declared control and the helper only
    # observed state between them.
    assert browser.clicks == ["window.Inventory.close", "window.Inventory.close"]
    assert browser.waits == [
        'JSON.parse(window.xlqy_ui_state()).open.includes("Inventory")===false'
    ]


@pytest.mark.parametrize(
    ("mode", "expected_ms", "expected_frames"),
    [("active", 32, 2), ("suspended", 150, 0)],
)
def test_window_frame_settle_is_bounded_when_background_tab_pauses_raf(
    mode: str, expected_ms: int, expected_frames: int
) -> None:
    # Arrange: execute the exact browser expression under an active or paused
    # animation-frame scheduler, with a virtual clock and no real browser.
    if not shutil.which("node"):
        pytest.skip("Node.js is needed to execute the browser settle expression")
    module = load_module()
    script = """
const vm = require('node:vm');
const [source, mode] = process.argv.slice(1);
let now = 0, nextId = 1, frameCount = 0;
const timers = new Map(), pausedFrames = new Map();
const schedule = (callback, delay) => {
  const id = nextId++;
  timers.set(id, {id, at: now + delay, callback});
  return id;
};
const context = {
  setTimeout: (callback, delay) => schedule(callback, delay),
  clearTimeout: (id) => timers.delete(id),
  requestAnimationFrame: (callback) => {
    if (mode === 'active') return schedule(() => {frameCount++; callback();}, 16);
    const id = nextId++;
    pausedFrames.set(id, callback);
    return id;
  },
  cancelAnimationFrame: (id) => {timers.delete(id); pausedFrames.delete(id);},
};
(async () => {
  let result = null, error = null;
  vm.runInNewContext(source, context).then(
    (value) => {result = value;},
    (failure) => {error = failure.message;},
  );
  for (let step = 0; step < 10 && result === null && error === null; step++) {
    if (!timers.size) break;
    const task = [...timers.values()].sort((left, right) =>
      left.at - right.at || left.id - right.id)[0];
    timers.delete(task.id);
    now = task.at;
    task.callback();
    await Promise.resolve();
  }
  process.stdout.write(JSON.stringify({result, error, now, frameCount,
    pendingTimers: timers.size, pendingFrames: pausedFrames.size}));
})().catch((failure) => {console.error(failure); process.exitCode = 1;});
"""

    # Act
    completed = subprocess.run(
        ["node", "-e", script, module.WINDOW_FRAME_SETTLE_JS, mode],
        capture_output=True,
        text=True,
        check=True,
        timeout=5,
    )
    observation = json.loads(completed.stdout)

    # Assert: two real frames win when available; otherwise the timer wins,
    # cleaning the pending frame and returning control to authoritative UI read.
    assert observation == {
        "result": True,
        "error": None,
        "now": expected_ms,
        "frameCount": expected_frames,
        "pendingTimers": 0,
        "pendingFrames": 0,
    }


def test_window_still_requires_authoritative_open_state_after_bounded_retries():
    # Arrange: all real control clicks fail to open Inventory.
    module = load_module()

    class ClosedWindowBrowser:
        def __init__(self):
            self.clicks = []
            self.waits = []

        def ev(self, expression):
            if expression == "JSON.parse(window.xlqy_ui_state()).open":
                return []
            assert expression == module.WINDOW_FRAME_SETTLE_JS
            return True

        def click(self, control):
            self.clicks.append(control)

        def wait(self, expression):
            self.waits.append(expression)
            raise AssertionError("Inventory did not open")

    browser = ClosedWindowBrowser()

    # Act / Assert: the fallback is only a clock, not an open-state bypass.
    with pytest.raises(AssertionError, match="Inventory did not open"):
        module.window(browser, "Inventory", "hud.action.inventory")
    assert browser.clicks == ["hud.action.inventory"] * 3
    assert browser.waits == [
        'JSON.parse(window.xlqy_ui_state()).open.includes("Inventory")===true'
    ]


def test_npc001_death_v2_is_a_strict_expected_runtime_asset():
    # Arrange
    module = load_module()

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["npc001-death-v2"]

    # Assert
    assert relative == "enemies/sheets/221b5422f8093d6b9bb7.png"
    assert expected_hash == (
        "527e1c6e65a2de7926289ea4dff58387e5b61b6132bd46825629c09a5ccdcc3d"
    )


def test_npc001_run_v2_is_a_strict_expected_runtime_asset():
    # Arrange
    module = load_module()

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["npc001-run-v2"]

    # Assert
    assert relative == "enemies/sheets/130babffda3b8a8f6d1b.png"
    assert expected_hash == (
        "2f2fcb1e37b1c4b3952772056935e0c4e2a3924c4b09dc40ecb6b87b742e7c55"
    )


def test_npc002_attack_partial_v2_is_a_strict_expected_runtime_asset():
    # Arrange
    module = load_module()

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS[
        "npc002-attack-v2-with-original-direction"
    ]

    # Assert
    assert relative == "enemies/sheets/f41b510058d946016687.png"
    assert expected_hash == (
        "f1a077e3ccfa7abb711ce8ab796c084b6c8a02d19c8d95d7d2a3a252fddcc95d"
    )


def test_npc002_death_v2_is_a_strict_expected_runtime_asset():
    # Arrange
    module = load_module()

    # Act
    relative, expected_hash = module.EXPECTED_ASSETS["npc002-death-v2"]

    # Assert
    assert relative == "enemies/sheets/97a5ebcfd9c1a151c9b7.png"
    assert expected_hash == (
        "22231bf50d43adf9a99790d1aa19bd860ba0b7267a44d9df3d558ae0965c7945"
    )
