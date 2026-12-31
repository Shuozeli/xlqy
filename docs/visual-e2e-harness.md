# Visual E2E and skill animation harness

Last verified: 2026-08-20

This document is the operational source of truth for XLQY's deterministic
visual tests. The detailed feature-by-feature coverage tracking now lives in
[`client-features.md`](client-features.md) and [`declarative-semantic-test-system.md`](declarative-semantic-test-system.md).

## Test philosophy

Screenshots and GIFs are review evidence, not golden-test inputs. A test passes
only when its typed state and semantic assertions pass. Images make animation,
asset, layout, layering, and timing defects inspectable without pretending that
pixel equality is a stable gameplay contract.

All gameplay scenarios are driven through `window.xlqy_cmd`; Playwright mouse
clicks must not be used to manufacture game state. Gameplay data travels over
the real binary WebSocket and FlatBuffers path. JSON reports are test-only
observability artifacts and are never served by a production game endpoint.

## Maintained suites

| Suite | Current scope | Primary evidence |
| --- | ---: | --- |
| Visual dashboard | world, character, inventory, skill, life skill, trade | six fixed-size screenshots and typed window/resource state |
| Character review | allocation, cancel, confirm | four screenshots and server-confirmed attributes |
| Inventory review | 200 slots, paging, carry, move, sort, equip, unequip | ten screenshots and complete UI/render state |
| Scenario review | 34 deterministic scenarios | 534 screenshots in the latest dual-Mac run |
| Skill behavior | all 166 player skills | 23,412 logical 20 ms frames, typed trace, per-skill GIF |
| BOSS candidates | 25 explicit-source candidates in the scenario aggregate; broader catalogue galleries remain separate | actor projection, sprite and screenshot evidence |

The 34-scenario aggregate contains 25 BOSS candidates plus actor health bars,
10-second walking, skill casting, NPC dialogue, onboarding, onboarding
reconnect, and three newbie objective flows.

## Deterministic scenario execution

The test controls both the browser clock and the debug server clock. Every
captured frame records logical time, predicted and confirmed position, action,
VFX, dialogue, task, inventory, UI state, render state, open windows, and the
client's latest authoritative projection where available.

Run all scenarios:

```bash
cd client/test
pnpm run scenario-review
```

Run a selected set:

```bash
XLQY_SCENARIOS=walk-10s,cast-skill pnpm run scenario-review
```

Two-way sharding is deterministic and weighted by logical advances, captures,
and setup retries:

```bash
XLQY_SHARD_TOTAL=2 XLQY_SHARD_INDEX=0 pnpm run scenario-review
XLQY_SHARD_TOTAL=2 XLQY_SHARD_INDEX=1 pnpm run scenario-review
```

Each concurrent shard requires its own server process, its own SQLite storage
file, and debug clock. The server clock is process-wide; sharing one process causes one
shard's pause or advance to race the other. A test URL may override `ws-url`
and `asset-base` only when `debug-simulation=1`; production builds continue to
use compile-time endpoints.

## Full skill behavior execution

The skill harness assigns work by estimated frame count (`sampleMs / 20ms`),
not by skill count. The latest two-way plan assigned 83 skills to each Mac and
balanced the expected work at 11,707 versus 11,705 frames.

Capture a shard without encoding:

```bash
XLQY_SKILL_PILOT_MODE=all \
XLQY_SKILL_PILOT_SHARD_TOTAL=2 \
XLQY_SKILL_PILOT_SHARD_INDEX=0 \
XLQY_SKILL_PILOT_ENCODE=0 \
pnpm exec node skill-behavior-pilot.mjs
```

The capture host writes JPEG frames and a typed trace. Final video encoding is
performed on `test-host-1`:

```bash
XLQY_SKILL_ENCODE_ROOT=/path/to/merged \
XLQY_SKILL_PILOT_KEEP_FRAMES=0 \
XLQY_FFMPEG_PATH=/opt/homebrew/bin/ffmpeg \
pnpm exec node encode-skill-behavior-shard.mjs
```

The encoder creates `animation.gif` and a first-frame preview one skill at a
time, then removes that skill's source JPEGs when
`XLQY_SKILL_PILOT_KEEP_FRAMES=0`. The merge step rejects missing or duplicate
global skill indices and requires exactly 166 typed traces.

## Dual-Mac infrastructure harness

`tools/remote-test-harness/run.py` incrementally mirrors only declared source
and data paths into a fixed cache directory on both Macs. It resolves hosts
from Tailscale, requires key-based SSH, checks free disk before syncing, and
keeps Cargo caches outside the mirrored workspace.

```bash
python3 tools/remote-test-harness/run.py
python3 tools/remote-test-harness/run.py --dry-run
python3 tools/remote-test-harness/run.py --no-sync
python3 tools/remote-test-harness/run.py --shard server
```

`rsync --delete` is limited to each declared destination below
`/tmp/xlqy-remote-harness/workspace`; it must never target a
home directory or an undeclared parent path. Generated reports are kept under
`client/test/artifacts` and are not source-control inputs.

## 2026-08-20 result and fly-VFX correction

The first complete run passed 164 of 166 skills. The two failures were:

| Skill | Failure |
| --- | --- |
| `道家/符术/002` 炼气符 | declared owner `fly` never became visible |
| `释家/密宗/016` 天神附体 | declared owner `fly` never became visible |

The presentation model had inferred “loop while status is active” from owner
targeting plus duration. That incorrectly classified finite recovery visuals as
status-bound effects, so release suppressed the one-shot clip while no matching
status reconciliation could recreate it.

`SkillVisualDeclaration` now carries an explicit `status_bound` flag. Only
`ENHANCE`, `REBOUND`, `IMMUNITY`, `TURN`, and `APPEND` declarations set it.
Owner `RECOVER` visuals therefore play a finite release-time `fly`, while real
buff/status visuals continue to follow authoritative status lifetime.

Both focused reruns passed against the fixed release WASM:

- 炼气符: 253 frames, observed `cast` and `fly`.
- 天神附体: 211 frames, observed `fly`.

The merged review report is consequently 166/166 with 23,412 frames. It is a
merge of the original 164 passing traces and the two focused fixed-WASM reruns,
not a new from-zero capture of all 166 skills. A clean full rerun remains useful
as the next aggregate confidence check, but is not required to validate this
specific regression.

## Required checks before committing harness changes

```bash
cargo fmt --manifest-path client/Cargo.toml --all -- --check
cargo test --manifest-path client/Cargo.toml -p xlqy-core skill_presentation
cargo test --manifest-path client/Cargo.toml -p xlqy-bevy \
  all_166_player_skills_have_an_explicit_presentation_lifecycle
cargo check --manifest-path client/Cargo.toml --workspace
cd client/test
pnpm run scenario-review-unit
pnpm run skill-behavior-sharding-unit
```

The latest verification passed 9/9 focused core presentation tests, the
166-skill lifecycle test, the client workspace check, 3/3 scenario-sharding
tests, and 2/2 skill-sharding tests.

## Evidence handling

Reviewable HTML, screenshots, and animations are served through the shared
Tailscale `serve-lib` daemon. They must not be committed, exposed through an
ad-hoc HTTP server, or treated as production game data. When disk pressure is
high, disposable Cargo target caches and already-encoded source frames may be
removed; source, typed traces, and final review artifacts must be preserved.
