# Semantic Test DSL Design

Status: review required before implementation

Last updated: 2026-08-18

## Decision summary

The XLQY semantic test DSL is a typed Rust builder owned by a single Rust test
runner. Playwright remains a thin browser adapter; it does not own expectations
or decide pass/fail.

The DSL describes:

- fixtures and their provenance;
- typed player/UI/game commands;
- logical-time checkpoints and event-relative anchors;
- components and cross-layer fields to observe;
- temporal and consistency contracts;
- diagnostic screenshot/video checkpoints;
- the minimum execution layer required by the case.

The DSL never stores approved screenshots or opaque state dumps. Contracts are
evaluated against typed semantic traces and produce structured diffs.

## Phase review rule

Every implementation phase is a hard review gate.

At the end of a phase, work stops and the review package is served through the
shared Tailscale `serve-lib` route. No work on the next phase begins until the
user explicitly accepts the current result.

Each review package contains:

1. phase scope and acceptance criteria;
2. changed files and public API;
3. unit/integration test results;
4. representative semantic traces and diff reports;
5. screenshots or a deterministic timeline when the phase affects rendering;
6. known gaps and intentionally deferred work;
7. a clear accept/revise decision point.

Screenshots are evidence for review, not the test oracle.

## Why Rust owns the DSL

The production presentation model and animation data are Rust types. A Rust DSL
therefore provides:

- compile-time component, field, command, and value types;
- one contract/diff engine for native component tests and browser E2E;
- direct reuse of pure animation/layout/projection functions;
- no duplicated assertion logic in specialized JavaScript scripts;
- refactor failures at compile time instead of silent string-path drift.

The existing Node/Playwright process becomes a persistent adapter controlled by
the Rust runner. It executes browser lifecycle and capture operations and
returns typed test-only trace payloads. It cannot mark a semantic case passed.

## Authoring shape

The initial DSL is an ordinary Rust builder, not a procedural macro. This keeps
the API debuggable and allows the domain types to settle before adding syntax
sugar.

```rust
scenario("movement/run-frame-selection")
    .category(Category::Movement)
    .layer(TestLayer::RealE2e)
    .fixture(
        fixture::fresh_player("runner")
            .profession(Profession::Daoist)
            .map(MapId::Hangzhou)
            .at(WorldPos::new(8_000, 7_500)),
    )
    .observe(every(logical_ms(10)).during(logical_secs(2)))
    .when("walk", at_start(), command::walk_to(8_800, 7_500))
    .anchor("run-start", event::player_action_started(Action::Run))
    .expect(at(anchor("run-start")), player().action().eq(Action::Run))
    .expect(
        during(anchor("run-start")..anchor("run-start") + logical_ms(800)),
        player().animation().requested_frame().follows_clip_time(),
    )
    .expect(always(), revisions().monotonic())
    .expect(always(), movement().prediction_gap().at_most(120.0))
    .evidence(screenshot::at(anchor("run-start")))
    .evidence(screenshot::on_failure());
```

The scenario name is stable and hierarchical. Categories come from a closed
enum aligned with the coverage matrix.

## Scenario grammar

Conceptually, every scenario compiles to this plan:

```text
Scenario
  Metadata
  Required execution layer
  Fixture
  Bindings
  Observation schedule
  Steps
    Command | Clock advance | Wait | Reconnect | Bind
  Anchors
  Contracts
  Evidence policy
  Cleanup
```

The Rust builder validates the plan before any adapter starts. Invalid plans
fail as `PlanError`, not as a browser timeout.

## Strong time types

Logical time and wall time are intentionally different types and cannot be
added or compared accidentally.

```rust
pub struct LogicalTime(Duration);
pub struct LogicalDelta(Duration);
pub struct WallTimeout(Duration);

logical_ms(80)                 // simulation/render time
wall_timeout_secs(10)          // network or asset readiness only
```

Logical time is used for gameplay and animation contracts. Wall time is used
only to bound asynchronous adapter work.

```rust
.wait(
    asset(player().sprite()).is_ready(),
    wall_timeout_secs(10),
)
.expect(at(logical_ms(240)), player().animation().requested_frame().eq(3))
```

Waiting for an asset never advances logical time.

## Absolute and event-relative time

Exact animation tests should normally be relative to a semantic event, not to
the wall-clock moment a browser command was sent.

```rust
.when("cast", at_start(), command::cast(SkillId::DaoistTalisman001))
.anchor("effect-start", event::effect_phase(EffectPhase::Started))
.expect(
    at(anchor("effect-start") + logical_ms(160)),
    effect("cast").animation().requested_frame().eq(2),
)
```

Available anchor sources include:

- command accepted;
- typed server event applied;
- client action transition;
- effect phase transition;
- dialogue node entered;
- task lifecycle transition;
- window opened;
- asset became ready;
- reconnect segment started.

Anchors must resolve exactly once unless explicitly declared repeatable.

## Fixtures and provenance

Every fixture declares how state was established.

```rust
pub enum FixtureProvenance {
    PureModel,
    InMemoryAdapter,
    TestServerSeed,
    ProductionGameplayFlow,
}
```

The required test layer restricts fixture provenance:

| Layer | Allowed fixture provenance |
| --- | --- |
| Pure policy | `PureModel` |
| Component | `PureModel`, `InMemoryAdapter` |
| Composed client | `PureModel`, `InMemoryAdapter` |
| Browser integration | `InMemoryAdapter`, `TestServerSeed` |
| Real E2E | `TestServerSeed` for identity/setup, then `ProductionGameplayFlow` for behavior under test |

A real E2E case cannot silently inject its expected postcondition. For example,
a task-acceptance scenario may provision a fresh character, but the task must be
accepted through the real dialogue and FlatBuffers path.

## Typed commands

Commands are a closed enum shared by the DSL and adapters.

```rust
pub enum TestCommand {
    WalkTo(WorldPos),
    Cast(SkillId),
    Talk(EntityBinding),
    ChooseDialogue(DialogueChoiceSelector),
    OpenWindow(WindowId),
    CloseWindow(WindowId),
    Ui(UiCommand),
    Reconnect,
}
```

Raw console strings are an adapter detail during migration. New tests do not
author `"walk 8000 7500"`, `"say 0"`, or `"window quest"` directly.

Dialogue selection uses capability-bound semantic selectors:

```rust
choice().text_contains("消灭害虫")
choice().text_eq("需要")
choice().only_continuation()
```

Ambiguous or absent choices fail closed.

## Bindings and selectors

Selectors locate a semantic component; bindings make dynamic identities stable
for later steps.

```rust
.bind(
    "guide",
    entity().kind(EntityKind::Npc).name("新手指导员").unique(),
)
.when("talk", after("approach"), command::talk(binding("guide")))
.expect(always(), entity(binding("guide")).sprite().is_ready())
```

Selectors never default to the first arbitrary match. They require `unique()`,
an explicit ordering rule, or an explicit allowance for multiple matches.

Primary selector families:

- `player()`;
- `entity(binding)` and `entities(selector)`;
- `window(WindowId)`;
- `slot(ContainerKind, index)`;
- `effect(binding)`;
- `dialogue()`;
- `task(TaskId)` and `objective(selector)`;
- `map()` and `minimap()`;
- `server_state()`, `client_state()`, `view_state()`, `render_plan()`, and
  `paint_trace()` for explicit cross-layer contracts.

## Observation schedule

Trace frequency and screenshot frequency are separate.

```rust
.observe(every(logical_ms(10)).during(logical_secs(2)))
.evidence(screenshot::at_times([0, 160, 400, 2_000]))
.evidence(screenshot::on_failure())
```

Observation policies:

```rust
observe::at([...])
observe::every(delta).during(duration)
observe::on_event(selector)
observe::before_and_after(step_id)
observe::while_contract_active(contract_id, delta)
```

The compiler automatically adds checkpoints required by exact contracts. A
contract cannot accidentally refer to a time that was never observed.

## Field access and matchers

Field accessors are typed methods, not string paths.

```rust
player().animation().action()                  // Field<Action>
player().animation().requested_frame()         // Field<i64>
window(WindowId::Inventory).visible()          // Field<bool>
slot(ContainerKind::Bag, 40).item_id()         // Field<Option<ItemId>>
task(task_id).objective(target).progress()      // Field<u32>
```

Generic matchers:

```rust
.eq(value)
.not_eq(value)
.one_of(values)
.is_some()
.is_none()
.approximately(value, tolerance)
.at_most(value)
.at_least(value)
.satisfies(named_predicate)
```

Domain matchers preserve intent in reports:

```rust
.follows_clip_time()
.is_asset_ready()
.uses_declared_fallback(FrameFallback::AssetPendingUseFrameZero)
.is_monotonic()
.matches_server()
.matches_view_state()
.changes_only_after(event)
```

Arbitrary unnamed closures are not permitted in committed E2E contracts because
they produce unreadable reports. A reusable predicate must have a stable name
and structured expected-value description.

## Temporal contracts

```rust
at(time)
during(range)
eventually_by(time)
never(range)
changes_at(time)
stable_during(range)
always()
```

Examples:

```rust
.expect(
    during(logical_ms(0)..logical_ms(800)),
    player().animation().requested_frame().follows_clip_time(),
)
.expect(
    never(logical_ms(0)..logical_secs(10)),
    player().position().snaps_back_more_than(32.0),
)
.wait(
    dialogue().portrait().is_asset_ready(),
    wall_timeout_secs(10),
)
.expect(
    stable_during(anchor("pause")..anchor("resume")),
    task(task_id).objective(target).progress(),
)
```

`eventually_by` uses logical time. Asynchronous adapter readiness uses a
separate `.wait(..., WallTimeout)` step.

## Cross-layer contracts

Cross-layer comparison is explicit about both sides.

```rust
.expect(
    always(),
    compare(
        server_state().player().position(),
        client_state().last_applied_position(),
    )
    .subject_to(PositionAuthorityPolicy::PredictedWhileMoving),
)
.expect(
    always(),
    compare(
        view_state().inventory().slot(40).item_id(),
        render_plan().slot(40).item_id(),
    )
    .equal(),
)
```

Policies are named domain rules. They replace blanket equality where the client
is intentionally predictive or presentation state is intentionally derived.

## Change-set contracts

Many regressions are caused by an unrelated state being overwritten. The DSL
can constrain what a step is allowed to change.

```rust
.after("periodic-snapshot")
.expect_changes_only([
    server_state().revision(),
    client_state().remote_entities(),
])
.expect_unchanged([
    client_state().predicted_position(),
    ui_state().open_windows(),
    ui_state().carried_item(),
])
```

This is preferred over comparing the entire state before and after. The test
declares the permitted mutation surface and reports every unexpected change.

## Animation contracts

The animation DSL mirrors the pure selection model:

```rust
player().animation()
    .sprite_ref().eq(SpriteRef::PlayerDaoist)
    .action().eq(Action::Run)
    .direction().eq(Direction::East)
    .row().eq(2)
    .frame_count().eq(8)
    .frame_ms().eq(80)
    .requested_frame().follows_clip_time()
    .displayed_frame().equals_requested_when_ready()
```

Fallback behavior is tested separately:

```rust
.given(asset_frame(3).pending())
.expect(at(logical_ms(240)), animation().requested_frame().eq(3))
.expect(at(logical_ms(240)), animation().displayed_frame().eq(0))
.expect(
    at(logical_ms(240)),
    animation().fallback().eq(FrameFallback::AssetPendingUseFrameZero),
)
```

The expected frame is calculated from the action anchor, not global application
uptime. This prevents an actor from starting an animation on an arbitrary frame.

## UI component contract DSL

Each component declares its finite states, commands, and test cases.

```rust
component::<InventoryWindow>(ComponentKind::Inventory)
    .states([
        "loading", "empty", "page-with-items", "carrying-item",
        "wrong-target", "server-pending", "failure",
    ])
    .commands([
        UiCommandKind::ChangeBagPage,
        UiCommandKind::PickSlot,
        UiCommandKind::DropSlot,
        UiCommandKind::SortBag,
    ])
    .case(inventory_cases::empty())
    .case(inventory_cases::cross_page_move())
    .case(inventory_cases::wrong_equip_target());
```

The registry audit reports:

```text
InventoryWindow
  states:      5/7 covered
  commands:    4/4 covered
  transitions: 8/12 covered
  missing:
    state=server-pending
    state=failure
    carrying-item -> window-closed
    carrying-item -> reconnect
```

This is the component coverage metric. Rust line coverage remains useful, but it
does not replace state/transition coverage.

## Evidence DSL

Evidence declarations cannot affect test outcome.

```rust
.evidence(screenshot::at(anchor("dialogue-open")))
.evidence(screenshot::before_and_after("equip"))
.evidence(screenshot::on_failure())
.evidence(video::from_trace().fps(20).only_on_failure())
```

The runner records a warning if a requested screenshot fails, but semantic pass
or fail remains unchanged unless the scenario explicitly tests the browser
capture adapter itself.

## Errors

Error categories are stable and machine-readable:

```rust
pub enum TestFailure {
    Plan(PlanError),
    Fixture(FixtureError),
    Adapter(AdapterError),
    Anchor(AnchorError),
    Contract(Vec<SemanticDiff>),
    Cleanup(CleanupError),
}
```

A timeout is never reported alone. The adapter failure includes the latest
semantic frame, outstanding wait condition, logical time, wall time, connection
state, and relevant protocol events.

## Compilation and execution model

```text
Rust scenario catalogue
       |
       v
Validated ScenarioPlan + Rust contract evaluators
       |
       +--> native/component adapter
       |
       +--> Node/Playwright adapter process
                 |
                 v
            WASM test hook
                 |
                 v
          typed SemanticFrame payloads
       |
       v
Rust semantic diff engine
       |
       v
report + diagnostic screenshots
```

The adapter IPC format is test-only and versioned. The initial implementation
may use strict serde JSON files or length-prefixed messages because it never
crosses a production serving boundary. The semantic model remains Rust-owned,
and unknown schema versions fail closed.

## Proposed crate and folder structure

```text
client/crates/testkit/
  src/
    lib.rs
    time.rs
    plan.rs
    fixture.rs
    command.rs
    selector.rs
    field.rs
    matcher.rs
    temporal.rs
    trace.rs
    diff.rs
    registry.rs
    report.rs

client/test/scenarios/
  mod.rs
  movement/
  combat/
  boss/
  dialogue/
  task/
  character/
  inventory/
  skill/
  life_skill/
  economy/
  social/
  world/

client/test/adapter/
  playwright-worker.mjs
```

Each category is a folder. Each component or workflow receives its own file;
the catalogue does not become one large scenario file.

## DSL implementation phases and review gates

### DSL Phase 0 — design review (this document)

Deliverables:

- authoring syntax;
- time and anchor semantics;
- fixture restrictions;
- selectors, fields, matchers, and temporal operators;
- component registry and coverage model;
- adapter ownership boundary;
- phase plan.

Gate: user approves or requests revisions. No code implementation begins before
approval.

### DSL Phase 1 — compile-only skeleton

Deliverables:

- `testkit` crate with plan/time/command/selector types;
- builder validation and compile-fail tests;
- one movement example that compiles into a printable `ScenarioPlan`;
- no production runtime changes.

Review evidence:

- API documentation;
- unit/compile-fail results;
- rendered plan report served through Tailscale.

Gate: stop for user review.

### DSL Phase 2 — trace and diff engine

Deliverables:

- typed `SemanticFrame` subset;
- matchers, temporal evaluation, and structured `SemanticDiff`;
- deliberate passing and failing in-memory traces;
- first-difference HTML report.

Review evidence:

- side-by-side semantic trace/diff report;
- no screenshot is necessary unless it improves explanation.

Gate: stop for user review.

### DSL Phase 3 — animation vertical slice

Deliverables:

- pure animation selection;
- requested/displayed frame trace;
- asset fallback state;
- one native test and one browser `cast-skill` case using the DSL.

Review evidence:

- semantic 10 ms timeline;
- selected screenshots at meaningful frames;
- deliberate asset-pending diff example.

Gate: stop for user review.

### DSL Phase 4 — first UI component

Deliverables:

- inventory component registration;
- state/command/transition coverage audit;
- migration of the ten current inventory cases;
- logical layout and item/icon selection traces.

Review evidence:

- component coverage matrix;
- before/after interaction screenshots;
- semantic state and diff report.

Gate: stop for user review.

### DSL Phase 5 — real movement consistency

Deliverables:

- server/client provenance revisions;
- position fields at every layer;
- migrated `walk-10s` case;
- repeated walk/stop and delayed stale-server-update cases.

Review evidence:

- position/revision timeline;
- screenshot/video diagnostics;
- proof that stale updates are ignored or a precise failure diff.

Gate: stop for user review before migrating the remaining components.

## Open design choices for review

1. The initial builder uses ordinary Rust methods. A procedural macro may be
   considered only after several real scenarios prove the vocabulary.
2. Component state/transition coverage is explicit rather than inferred from
   Rust branch coverage.
3. Screenshots default to declared checkpoints plus failures, not every trace
   frame.
4. Exact animation time is event-relative. Network and asset readiness use
   explicit wall-time waits without advancing simulation time.
5. The Rust runner owns pass/fail; Playwright is an adapter only.
