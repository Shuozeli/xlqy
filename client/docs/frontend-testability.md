# Frontend testability and coverage contract

## Current measured baseline

Measured with `cargo llvm-cov` on 2026-08-21 during the historical Bevy-native
screen migration. These values remain the last measured baseline; the renderer
direction changed on 2026-08-23 but the coverage debt did not disappear.

| Scope | Lines | Functions | Meaning |
|---|---:|---:|---|
| `xlqy-core` | 93.23% | 91.35% | Current gate failure; new assistant, animation, dialogue, motion, skill-presentation, and world paths are not yet fully covered |
| `xlqy-app` | 100% | 100% | Platform-independent client state/event/effect/update shell |
| `xlqy-wire` | 78.68% | 66.02% | FlatBuffers conversion and typed event application |
| Complete workspace | 57.21% | 62.18% | Includes the roughly 6,000-line legacy presentation/browser adapter and all wire decoding |

The core percentage is not presented as whole-frontend coverage. The current
core gate fails and is recorded as migration debt rather than hidden behind the
older 98% measurement. The workspace number stays visible until both
presentation adapters are thin enough to exercise through deterministic trace
tests and headless Bevy world tests.

## Enforced gate

`cargo coverage-core` and `cargo coverage-app` fail below 97% lines or 97%
functions. These gates must not use coverage-ignore attributes.
`cargo coverage-workspace` produces the honest whole-workspace JSON report at
`target/coverage-workspace.json`.

At the 2026-08-21 baseline, `coverage-core` correctly exits nonzero while
`coverage-app` passes. Phase work must not lower any percentage, and restoring
the core/app/wire contracts is part of the migration rather than a waiver.

## Composition boundaries

The frontend follows ports-and-adapters at failure boundaries:

1. `xlqy-core`: pure typed state transitions and `ViewState`; no Bevy,
   websocket, JavaScript, or FlatBuffers.
2. `xlqy-wire`: FlatBuffers encoding/decoding and typed events; byte fixtures
   exercise protocol compatibility.
3. `action_dispatch`: decides typed versus explicitly legacy delivery through
   `UiActionTransport`. Tests replace the websocket with a recorder or a failing
   transport.
4. Bevy world adapter: projects world views into ECS entities and translates
   world input. It must not own gameplay policy.
5. egui screen adapter: projects UI views, emits typed `UiEvent`s, and reports
   semantic trace and input-capture state. It must not own gameplay policy or
   paint world entities.

## Remaining refactor sequence

1. Replace legacy `serde_json::Value` UI decisions in `main.rs` with typed
   `ViewState` inputs.
2. Move scene ordering, movement orchestration, HUD command mapping, and asset
   resolution into small pure modules; leave Bevy systems as resource adapters.
3. Add one FlatBuffers fixture per `AnyS2c` union member and require 97% for
   `xlqy-wire`.
4. Exercise egui screen components through semantic source-coordinate traces
   and typed interactions; exercise Bevy world components in a headless minimal
   `App`. Browser-only websocket/audio/bootstrap code remains a thin
   smoke-tested adapter.
5. Raise the gate from core-only to all non-platform modules, then to the full
   native workspace once `main.rs` contains orchestration only.

## Rules for new code

- Every state decision is a pure function or a trait-backed component.
- Network, clock, storage, audio, and asset loading enter through replaceable
  ports.
- A failed dependency must be assertable without a browser or live server.
- New protocol union members require encode/decode/apply tests in the same
  change.
- Coverage exclusions are not a substitute for extracting policy from an I/O
  adapter.
