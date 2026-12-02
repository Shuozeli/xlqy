# Declarative Semantic Test System

Status: proposed

Last updated: 2026-08-18

## Decision

XLQY will not use screenshot golden tests or pixel-diff baselines as its test
oracle. Screenshots remain diagnostic artifacts for human review, but pass/fail
comes from typed semantic state, deterministic logical time, render selection,
and cross-layer consistency.

The system answers questions such as:

- Which component was visible at logical time `t`?
- Which animation action/track, direction row, and frame should it select?
- Which frame was requested, and which frame was actually drawn?
- Did an unloaded texture cause a deliberate frame-zero fallback?
- Which asset identity, layout rectangle, z-layer, text, and color were used?
- Which server revision and client event produced the rendered state?
- Did a value change at the right time and remain stable outside that interval?
- Where did two layers first diverge: server, client domain state, view model,
  render plan, asset resolution, or the painter?

This is a semantic and temporal diff system, not a stored-state snapshot system.

## Why screenshots are not the oracle

Pixel comparison is unstable under font rasterization, GPU/backend differences,
texture upload timing, antialiasing, and platform scaling. More importantly, it
does not explain the cause of a failure.

A screenshot can show that a player appears frozen. A semantic trace can say:

```text
t=240ms component=world/player
expected animation.requested_frame = 3
actual   animation.requested_frame = 3
actual   animation.displayed_frame = 0
reason   asset_pending
asset    sprite/player/daoist/run?direction=2&frame=3
```

That result is actionable and independent of the exact pixels.

## Core model: one typed semantic frame

Every controlled render produces one `SemanticFrame`. The model lives in a new
platform-independent Rust crate, tentatively `client/crates/testkit`, and is
shared by native component tests and the test-only WASM inspection hook.

```rust
pub struct SemanticFrame {
    pub schema_version: u32,
    pub scenario_id: ScenarioId,
    pub logical_time: Duration,
    pub render_frame: u64,
    pub clock_segment: u32,
    pub provenance: StateProvenance,
    pub components: Vec<ComponentTrace>,
    pub events: Vec<TraceEvent>,
}

pub struct StateProvenance {
    pub server_snapshot_revision: Option<u64>,
    pub server_event_sequence: Option<u64>,
    pub client_apply_sequence: u64,
    pub view_revision: u64,
}

pub struct ComponentTrace {
    pub id: ComponentId,
    pub kind: ComponentKind,
    pub visible: bool,
    pub state: ComponentState,
    pub layout: Option<LayoutTrace>,
    pub paint: Vec<PaintTrace>,
    pub children: Vec<ComponentId>,
}
```

`ComponentId` is stable and semantic, for example:

```text
world/player/self
world/entity/{runtime_entity_id}
overlay/entity/{runtime_entity_id}/name
overlay/entity/{runtime_entity_id}/life
hud/player/life
window/inventory
window/inventory/bag/slot/040
window/dialogue/portrait
effect/{effect_instance_id}
```

Runtime entity IDs are allowed where identity itself is under test. Tests that
do not care about a generated ID bind a named selector once, then refer to the
binding.

## Animation and sprite trace

Animation selection must be extracted from `draw_sprite_anim` into a pure
function. Rendering consumes its result; tests call the same function directly.

```rust
pub struct AnimationSelection {
    pub sprite_ref: String,
    pub action: String,
    pub direction: i64,
    pub direction_row: i64,
    pub frame_count: i64,
    pub frame_ms: i64,
    pub phase_ms: i64,
    pub requested_frame: i64,
    pub displayed_frame: Option<i64>,
    pub requested_asset: String,
    pub displayed_asset: Option<String>,
    pub fallback: Option<FrameFallback>,
}

pub enum FrameFallback {
    AssetPendingUseFrameZero,
    MissingSprite,
    InvalidGeometry,
    MissingActionUseDefault,
}
```

The trace deliberately distinguishes:

1. semantic action selected by gameplay (`站立`, `跑步`, `死亡`, skill action);
2. animation track/action descriptor selected from the sprite manifest;
3. direction and atlas row;
4. frame expected from logical time;
5. frame actually available and drawn;
6. fallback reason.

The painter must not recompute these decisions. It receives an
`AnimationSelection` and only performs asset lookup and drawing.

## UI component trace

Each UI component exposes semantic output, not a dump of egui internals.

```rust
pub struct LayoutTrace {
    pub rect: LogicalRect,
    pub clip_rect: LogicalRect,
    pub z_layer: i32,
    pub anchor: Anchor,
}

pub enum PaintTrace {
    Text {
        role: TextRole,
        value: String,
        color: SemanticColor,
        rect: LogicalRect,
    },
    Image {
        role: ImageRole,
        asset_ref: String,
        loaded: bool,
        rect: LogicalRect,
    },
    Bar {
        role: BarRole,
        current: i64,
        maximum: i64,
        fraction_milli: u16,
        rect: LogicalRect,
    },
    Slot {
        container: ContainerKind,
        index: u32,
        item_id: Option<String>,
        quantity: u32,
        icon_ref: Option<String>,
    },
}
```

Logical coordinates are compared, not device pixels. Color assertions use
semantic tokens such as `ActorName::Boss` or `TaskState::Complete`; the theme
adapter separately maps those tokens to RGBA. A focused unit test verifies the
token mapping.

## The five comparison boundaries

Every scenario can compare adjacent layers. This makes a failure localizable.

```text
Server state/event
        |
        v
Client domain state
        |
        v
ViewState / presentation model
        |
        v
Render plan (selection, layout, z-order)
        |
        v
Resolved paint trace (actual asset/frame drawn)
```

| Boundary | Example invariant |
| --- | --- |
| Server -> client | Applied revision never decreases; a delayed snapshot cannot replace newer position state |
| Client -> view | Bag slot 40 contains the same item identity and quantity |
| View -> render plan | The open inventory page produces exactly 40 slot components with global indices 40-79 |
| Render plan -> paint | Requested icon/sprite resolves, or a declared fallback reason is present |
| Frame -> next frame | Only fields permitted by elapsed logical time and events may change |

The system never compares an entire opaque state dump. It compares named
contracts at these boundaries and reports every mismatched field path.

## Declarative contract DSL

Tests use a typed Rust builder. This keeps component contracts compile-checked
and avoids stringly typed assertions spread across JavaScript.

Illustrative API:

```rust
scenario("player-run-frames")
    .given(player().at(1000, 1000).facing(Direction::East))
    .when(at_ms(0), command::walk_to(1600, 1000))
    .expect(at_ms(0), player().action(Action::Run))
    .expect(at_ms(0), player().animation().row(2).frame(0))
    .expect(at_ms(80), player().animation().row(2).frame(1))
    .expect(at_ms(160), player().animation().row(2).frame(2))
    .expect(
        during_ms(0..800),
        player().animation().frame_by(|t, clip| (t / clip.frame_ms) % clip.frames),
    )
    .expect(always(), revisions().monotonic())
    .expect(always(), prediction_gap().at_most(120.0));
```

Supported temporal operators:

| Operator | Meaning |
| --- | --- |
| `at(t)` | Contract must hold at one exact logical time |
| `during(a..b)` | Contract must hold for every captured frame in an interval |
| `eventually_by(t)` | Contract becomes true no later than `t` |
| `never(a..b)` | A state/event must not occur in the interval |
| `changes_at(t)` | Field changes exactly at the declared transition |
| `stable_during(a..b)` | Selected fields do not change |
| `monotonic()` | Sequence/revision/progress never moves backwards |
| `matches_formula(f)` | Expected value is calculated from logical time/state |
| `equals_layer(path)` | The same semantic value agrees across two layers |

Exact time assertions use controlled logical time. `eventually_by` is reserved
for asynchronous work outside simulation time, such as texture loading or a
network response, and reports both wall-clock wait and logical time.

## Diff model

Failures are structured values, not assertion strings.

```rust
pub struct SemanticDiff {
    pub scenario_id: ScenarioId,
    pub logical_time: Duration,
    pub component_id: ComponentId,
    pub layer: TraceLayer,
    pub path: FieldPath,
    pub expected: ExpectedValue,
    pub actual: ActualValue,
    pub kind: DiffKind,
    pub provenance: StateProvenance,
}

pub enum DiffKind {
    MissingComponent,
    UnexpectedComponent,
    WrongValue,
    EarlyTransition,
    LateTransition,
    StaleRevision,
    IllegalChange,
    AssetPending,
    AssetMissing,
    FallbackMismatch,
}
```

Example report:

```text
FAIL player-run-frames at 240ms
component: world/player/self
layer: resolved-paint
path: animation.displayed_frame
expected: 3
actual: 0
kind: AssetPending
requested_asset: sprite/player/daoist/run?d=2&f=3
server_revision: 91
client_apply_sequence: 144
```

Reports group diffs by component, logical time, and boundary. The HTML dashboard
can link the corresponding screenshot, but the screenshot never determines the
result.

## Test base and component registry

Every frontend component registers one `ComponentTestContract`:

```rust
pub trait ComponentTestContract {
    fn component_kind(&self) -> ComponentKind;
    fn fixture(&self, name: &str) -> TestFixture;
    fn cases(&self) -> Vec<ComponentCase>;
    fn trace(&self, input: &ComponentInput) -> ComponentTrace;
}
```

The registry enforces that every production component folder has:

1. at least one default render case;
2. each declared state/variant represented by a case;
3. each input command represented by a transition case;
4. loading, empty, disabled, and failure states where applicable;
5. a declared list of fields intentionally not compared;
6. no unregistered component kind in a full `ViewState` traversal.

Coverage is therefore measured as a finite state/transition matrix, not as the
number of screenshots. A component with ten screenshots but five untested
states reports those five states as missing.

## Test layers

| Layer | Runtime | Purpose | Screenshot |
| --- | --- | --- | --- |
| L0 pure policy | Native Rust | Reducers, animation selection, layout math, semantic colors, projections | Never |
| L1 component | Native in-memory egui/test renderer | One component, all states and transitions | On failure only if useful |
| L2 composed client | Native or WASM with fake ports | Window composition, z-order, commands, clock | Optional diagnostic |
| L3 browser integration | WASM in Chromium, controlled assets | Browser/texture/DOM adapter correctness | Checkpoints and failures |
| L4 real E2E | Production client + server + SQLite storage + FlatBuffers | Cross-process consistency and workflows | Checkpoints and failures |

Most cases should run at L0 or L1. L4 is deliberately smaller and proves that
the real adapters preserve the same contracts.

## Scenario execution

The browser runner remains a thin coordinator:

1. start an isolated account and deterministic fixture;
2. pause client and server simulation clocks;
3. issue typed commands;
4. advance to the next declared logical checkpoint;
5. collect one typed `SemanticFrame`;
6. run the shared diff engine;
7. capture a screenshot only at declared review checkpoints or on failure;
8. resume clocks in `finally`;
9. write the semantic diff report and diagnostic artifacts.

High-frequency tests no longer need 201 screenshots. A 10 ms, 2-second skill
test stores 201 small semantic frames, but captures only selected review frames
and any failing frame. This makes broader temporal coverage cheaper.

## Async asset loading

Simulation time and asset readiness are separate dimensions. Tests must not
hide this distinction with arbitrary sleeps.

Each resolved paint trace records:

- requested asset identity;
- load state: `NotRequested`, `Pending`, `Ready`, or `Failed`;
- requested animation frame;
- displayed animation frame;
- fallback rule applied;
- wall-clock asset wait duration.

Tests may first use `eventually_by_wall_time` to establish that required assets
are ready, then freeze asset state and advance logical time. Animation frame
tests are invalid if readiness is still changing unless fallback behavior is
the subject of the test.

## Cross-layer consistency for movement

Movement contracts specifically track independent position concepts:

```text
server_authoritative_position
last_applied_server_position + revision
client_predicted_position
rendered_position
camera_position
```

Required invariants include:

- server revisions and client apply sequences are monotonic;
- a position update based on an older sequence is ignored;
- rendering follows predicted position while locally moving;
- an accepted correction follows the declared smoothing policy;
- a periodic non-position snapshot cannot mutate movement state;
- reconnect establishes a new segment explicitly instead of silently resetting
  the trace origin.

This turns the historical “server overrides the player” problem into a stable,
reproducible contract rather than a visual observation.

## Reports and artifacts

Each run produces:

```text
run-manifest
case results
semantic frames
semantic diffs
protocol event references
screenshots at review/failure checkpoints
optional video assembled from selected screenshots
```

The run manifest records commit, build profile, trace schema version, protocol
schema version, browser, viewport, fixture identity, server build, storage
file, and clock configuration.

Test artifacts may use JSON internally. They are files produced by the test
harness and are never served as production game data. User-reviewable reports
are published only through the shared Tailscale `serve-lib` route.

## Mandatory phase review gates

Every phase stops for user review. The next phase may begin only after explicit
acceptance. Each phase publishes its semantic report, tests, known gaps, and any
useful screenshots or timeline through Tailscale `serve-lib`. Screenshots remain
review evidence and never become the pass/fail oracle.

The DSL is designed before the trace foundation is implemented. Its detailed
syntax and execution model are defined in `docs/semantic-test-dsl-design.md`.

## Migration from current harnesses

### Phase 0: DSL design

1. Agree on typed authoring, time/anchor semantics, fixtures, selectors,
   temporal contracts, evidence policy, and component coverage.
2. Stop for review before creating the `testkit` crate.

### Phase 1: typed trace foundation

1. Add the `testkit` crate with `SemanticFrame`, component trace types, temporal
   contracts, and `SemanticDiff`.
2. Add provenance revisions to client application state.
3. Replace the ad hoc `serde_json::json!` render report with a typed
   `SemanticFrame` projection in test/debug builds.
4. Keep the existing `xlqy_render()` compatibility hook temporarily, generated
   from the typed trace rather than assembled independently.
5. Stop and publish the phase review package.

### Phase 2: animation and world renderer

1. Extract pure animation selection from `draw_sprite_anim`.
2. Record requested versus displayed frames and asset state.
3. Extract painter ordering and overlay geometry into typed render-plan
   functions.
4. Migrate movement, skill timeline, actor bars, and BOSS gallery first.
5. Stop and publish the phase review package.

### Phase 3: UI component registry

1. Register character, inventory, skill, life skill, task, and dialogue
   components.
2. Require declared variants and transitions for each component.
3. Continue with storage, shop, trade, team, friend, guild, nearby, user data,
   pet, task query, chat, and system settings.
4. Stop after each component-category migration and publish its review package.

### Phase 4: real E2E consistency

1. Add server/client revision provenance.
2. Add delayed position correction and reconnect scenarios.
3. Add task execution/turn-in/reward, BOSS combat, and two-client trade.
4. Produce one current categorized dashboard from semantic results.
5. Stop and publish the phase review package.

### Phase 5: remove legacy test paths

1. Delete duplicated assertion logic from specialized JavaScript scripts after
   their cases run through the shared contract engine.
2. Retain a single browser coordinator and report generator.
3. Fail the registry audit when a production component or state has no declared
   test coverage.
4. Stop and publish the final migration review package.

## Initial acceptance criteria

The first usable version is complete when:

- animation selection is pure and has exhaustive direction/action/frame tests;
- traces expose requested and displayed animation frames;
- one UI component and one world component use the same contract/diff engine;
- `walk-10s` and `cast-skill` are expressed with temporal contracts;
- a deliberately delayed old position update produces a `StaleRevision` diff
  or is proven ignored;
- screenshots can be disabled without changing pass/fail results;
- reports show the first divergent layer and field path;
- the existing controlled clock invariants continue to pass.

## Non-goals

- Pixel-perfect screenshot comparison.
- Storing complete opaque state dumps as approved baselines.
- Making browser automation the primary place for gameplay assertions.
- Exposing test trace or debug clock endpoints in production.
- Replacing FlatBuffers gameplay messages with a test protocol.
