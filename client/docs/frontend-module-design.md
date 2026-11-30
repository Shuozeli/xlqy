# XLQY frontend module design

Status: accepted architecture, with presentation migration in progress

Decision: use Bevy as the Rust/WASM scheduler and sole world renderer, and use
an isolated egui adapter as the sole screen-space UI renderer. Do not
reintroduce a JS renderer or Lightyear. The active presentation plan is
[`../../docs/egui-screen-bevy-world-plan.md`](../../docs/egui-screen-bevy-world-plan.md);
the Bevy-native screen-UI plan is historical.

## 1. Problem statement

The current frontend has good typed foundations (`xlqy-core` and `xlqy-wire`),
but the executable still concentrates roughly 5,500 lines in `src/main.rs`.
That file currently owns all of these responsibilities:

- browser callbacks, WebSocket framing, HTTP fetches, audio, and debug exports;
- authoritative world snapshots and several global inboxes;
- movement prediction, acknowledgement handling, and path requests;
- map JSON parsing, scene ordering, assets, and world rendering;
- HUD and every gameplay window;
- old JSON gameplay projections alongside the typed FlatBuffers path.

Splitting those functions into arbitrary files would hide the problem without
fixing it. The design must separate policy from effects and give every state a
single owner.

## 2. Architecture

The target has four layers with one-way dependencies:

```text
xlqy-core                 pure domain and UI state
    ▲
    │
xlqy-app                  client state machine and typed effects
    ▲                         ▲
    │                         │
xlqy-wire                 FlatBuffers codec
    ▲                         ▲
    └──────── xlqy-bevy ──────┘
              runtime adapters + presentation
```

Dependency rules:

- `core` imports no Bevy, egui, browser API, FlatBuffers, JSON, clock, or I/O.
- `app` imports `core`, but no Bevy, egui, `web-sys`, or FlatBuffers-generated
  types.
- `wire` maps FlatBuffers bytes to/from the typed contracts used by `app` and
  `core`. Generated FlatBuffers types never leave `wire`.
- `xlqy-bevy` may import all three, but contains no gameplay decisions. It
  translates platform input to typed events, executes effects, projects world
  views into Bevy ECS entities, and projects screen views into modular egui
  surfaces.
- Production gameplay and serving paths do not carry `serde_json::Value`.
  Validated JSON declarations/configuration are converted to typed models at
  their ingestion boundary and are never passed to a renderer.

## 3. State and effect model

### State owners

| State | Sole owner | Update source | Renderer access |
|---|---|---|---|
| Authoritative gameplay world | `ClientState.world` | typed server events | immutable projection |
| Static item/skill catalogue | `ClientState.catalogue` | login/catalogue event | joined into projections |
| UI interaction state | `UiModel` in `ClientState` | `UiEvent` reducer | `ViewState` only |
| Local movement prediction | `MovementController` | input, frame delta, movement ack | `MovementView` |
| Connection/liveness | `ConnectionState` | transport events/heartbeat | status projection |
| Map/scene resources | `SceneState` | typed asset results | `SceneView` |
| Texture/GPU handles | Bevy presentation adapter | asset loader | adapter-local only |

There must not be a second copy of player position in a JSON snapshot, a Bevy
resource, and a global mutex. The authoritative confirmed position and local
predicted position have distinct fields and distinct meanings.

### Input flow

```text
keyboard / pointer / egui response and Bevy world hit testing
          │
          ▼
      ClientEvent
          │
          ▼
 update(&mut ClientState, event)
          │
          ├── state mutation
          └── Vec<ClientEffect>
                    │
                    ▼
              Bevy effect runner
```

Representative contracts:

```rust
pub enum ClientEvent {
    Ui(UiEvent),
    Server(ServerEvent),
    MovementInput(MovementInput),
    PathResolved(PathResult),
    AssetResolved(AssetResult),
    Connection(ConnectionEvent),
    Frame { delta_ms: u32 },
}

pub enum ClientEffect {
    Send(ClientCommand),
    FetchMap { map_id: MapId },
    RequestPath(PathRequest),
    PlaySound(AssetId),
    ExportDebug(DebugProjection),
}

pub enum ClientCommand {
    AllocateStat { stat: Stat, points: u8 },
    Equip { bag_slot: u8 },
    Unequip { equip_slot: EquipSlot },
    MoveItem { from: SlotRef, to: SlotRef },
    UseItem { bag_slot: u8 },
    UpgradeSkill { skill_id: SkillId },
    UseSkill { skill_id: SkillId, target: TargetRef },
    Movement(MoveCommand),
    // dialogue/task/social/trade commands are added as typed variants
}
```

`ServerAction { verb, arg, idx }` and `Actions(Vec<(String, String, u64)>)` are
migration shims, not target APIs. A command that has not been migrated must be
represented explicitly as `ClientCommand::Legacy`, so it is searchable and
measurable; there is no silent string fallback.

### Server flow

```text
WebSocket bytes
    │
    ▼
xlqy-wire decode
    │
    ▼
ServerEvent
    │
    ▼
update(ClientState, ClientEvent::Server(...))
```

Periodic heartbeat updates only liveness. A position acknowledgement updates
movement confirmation/reconciliation, not the local render position blindly.
Inventory, attributes, tasks, social state, and trade update only from their
typed domain events or an explicit resync snapshot.

## 4. Target workspace and module tree

Every domain is a directory module. We do not create new top-level files such as
`movement.rs`, `scene.rs`, `inventory.rs`, or `transport.rs`. A domain directory
owns its model, events, update logic, projections, ports, adapters, and tests in
separate leaf files. `mod.rs` is a small public facade, never the implementation.

The production renderer roots are fixed:

```text
client/src/
├── game_render/     # Bevy world entities, camera, overlays, animation and VFX
├── screen_ui/       # egui root, shared components, screen domains and trace
├── platform/        # browser/network/audio/static-resource adapters
├── movement_sync/   # runtime movement orchestration over typed app state
└── main.rs          # composition and schedule only
```

The larger tree below is a domain-decomposition catalogue created before the
renderer ownership decision. It remains useful for leaf-file boundaries, but
its generic `presentation/hud/windows` paths are not literal target paths:
world entries belong in `game_render/`, screen entries belong in `screen_ui/`,
and no production `legacy/json` subtree may be restored.

```text
client/
├── crates/
│   ├── core/                                  # pure domain + UI rules
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── character/
│   │       │   ├── mod.rs
│   │       │   ├── model.rs
│   │       │   ├── attributes.rs
│   │       │   ├── equipment.rs
│   │       │   ├── projection.rs
│   │       │   └── tests/
│   │       │       ├── mod.rs
│   │       │       ├── attributes.rs
│   │       │       └── equipment.rs
│   │       ├── inventory/
│   │       │   ├── mod.rs
│   │       │   ├── model.rs
│   │       │   ├── slots.rs
│   │       │   ├── commands.rs
│   │       │   ├── reducer.rs
│   │       │   ├── projection.rs
│   │       │   ├── tooltip.rs
│   │       │   └── tests/
│   │       │       ├── mod.rs
│   │       │       ├── move_item.rs
│   │       │       ├── equipment.rs
│   │       │       └── tooltip.rs
│   │       ├── skills/
│   │       │   ├── mod.rs
│   │       │   ├── model.rs
│   │       │   ├── catalogue.rs
│   │       │   ├── commands.rs
│   │       │   ├── reducer.rs
│   │       │   ├── projection.rs
│   │       │   └── tests/
│   │       │       ├── mod.rs
│   │       │       ├── learning.rs
│   │       │       └── casting.rs
│   │       ├── tasks/
│   │       │   ├── mod.rs
│   │       │   ├── model.rs
│   │       │   ├── objectives.rs
│   │       │   ├── commands.rs
│   │       │   ├── reducer.rs
│   │       │   ├── projection.rs
│   │       │   └── tests/
│   │       │       ├── mod.rs
│   │       │       ├── lifecycle.rs
│   │       │       └── query.rs
│   │       ├── social/
│   │       │   ├── mod.rs
│   │       │   ├── team/
│   │       │   │   ├── mod.rs
│   │       │   │   ├── model.rs
│   │       │   │   ├── commands.rs
│   │       │   │   ├── reducer.rs
│   │       │   │   └── projection.rs
│   │       │   ├── friends/
│   │       │   │   ├── mod.rs
│   │       │   │   ├── model.rs
│   │       │   │   ├── commands.rs
│   │       │   │   ├── reducer.rs
│   │       │   │   └── projection.rs
│   │       │   ├── trade/
│   │       │   │   ├── mod.rs
│   │       │   │   ├── model.rs
│   │       │   │   ├── commands.rs
│   │       │   │   ├── reducer.rs
│   │       │   │   └── projection.rs
│   │       │   └── tests/
│   │       │       ├── mod.rs
│   │       │       ├── team.rs
│   │       │       ├── friends.rs
│   │       │       └── trade.rs
│   │       ├── world/
│   │       │   ├── mod.rs
│   │       │   ├── snapshot.rs
│   │       │   ├── entity.rs
│   │       │   ├── map.rs
│   │       │   ├── portal.rs
│   │       │   ├── combat.rs
│   │       │   └── dialogue.rs
│   │       ├── movement/
│   │       │   ├── mod.rs
│   │       │   ├── position.rs
│   │       │   ├── direction.rs
│   │       │   ├── speed.rs
│   │       │   ├── waypoint.rs
│   │       │   └── tests/
│   │       │       ├── mod.rs
│   │       │       ├── direction.rs
│   │       │       └── waypoint.rs
│   │       ├── ui/
│   │       │   ├── mod.rs
│   │       │   ├── model.rs
│   │       │   ├── event.rs
│   │       │   ├── reducer.rs
│   │       │   ├── projection.rs
│   │       │   ├── text.rs
│   │       │   ├── window/
│   │       │   │   ├── mod.rs
│   │       │   │   ├── id.rs
│   │       │   │   ├── state.rs
│   │       │   │   └── ordering.rs
│   │       │   ├── modal/
│   │       │   │   ├── mod.rs
│   │       │   │   ├── model.rs
│   │       │   │   └── reducer.rs
│   │       │   └── tests/
│   │       │       ├── mod.rs
│   │       │       ├── commands.rs
│   │       │       ├── windows.rs
│   │       │       └── modal.rs
│   │       └── testing/                       # test support, not production policy
│   │           ├── mod.rs
│   │           ├── fixture.rs
│   │           ├── fake_server.rs
│   │           └── simulator.rs
│   ├── app/                                   # platform-independent client runtime
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── client/
│   │       │   ├── mod.rs
│   │       │   ├── state.rs
│   │       │   ├── event.rs
│   │       │   ├── effect.rs
│   │       │   ├── update.rs
│   │       │   ├── projection.rs
│   │       │   └── tests/
│   │       │       ├── mod.rs
│   │       │       ├── startup.rs
│   │       │       └── failure.rs
│   │       ├── command/
│   │       │   ├── mod.rs
│   │       │   ├── model.rs
│   │       │   ├── from_ui.rs
│   │       │   ├── validation.rs
│   │       │   └── tests.rs
│   │       ├── session/
│   │       │   ├── mod.rs
│   │       │   ├── state.rs
│   │       │   ├── event.rs
│   │       │   ├── update.rs
│   │       │   ├── liveness.rs
│   │       │   └── tests.rs
│   │       ├── movement/
│   │       │   ├── mod.rs
│   │       │   ├── state.rs
│   │       │   ├── input.rs
│   │       │   ├── command.rs
│   │       │   ├── advance.rs
│   │       │   ├── checkpoint.rs
│   │       │   ├── reconcile.rs
│   │       │   ├── projection.rs
│   │       │   └── tests/
│   │       │       ├── mod.rs
│   │       │       ├── long_walk.rs
│   │       │       ├── delayed_ack.rs
│   │       │       ├── correction.rs
│   │       │       └── reconnect.rs
│   │       ├── scene/
│   │       │   ├── mod.rs
│   │       │   ├── state.rs
│   │       │   ├── event.rs
│   │       │   ├── effect.rs
│   │       │   ├── update.rs
│   │       │   ├── projection.rs
│   │       │   └── tests.rs
│   │       └── testing/
│   │           ├── mod.rs
│   │           ├── harness.rs
│   │           ├── recording_effects.rs
│   │           └── failing_effects.rs
│   └── wire/                                  # FlatBuffers boundary
│       └── src/
│           ├── lib.rs
│           ├── framing/
│           │   ├── mod.rs
│           │   ├── reader.rs
│           │   ├── writer.rs
│           │   ├── error.rs
│           │   └── tests.rs
│           ├── inbound/
│           │   ├── mod.rs
│           │   ├── envelope.rs
│           │   ├── auth/
│           │   │   ├── mod.rs
│           │   │   ├── decode.rs
│           │   │   └── fixtures.rs
│           │   ├── world/
│           │   │   ├── mod.rs
│           │   │   ├── decode.rs
│           │   │   ├── apply.rs
│           │   │   └── fixtures.rs
│           │   ├── movement/
│           │   │   ├── mod.rs
│           │   │   ├── decode.rs
│           │   │   ├── apply.rs
│           │   │   └── fixtures.rs
│           │   ├── inventory/
│           │   │   ├── mod.rs
│           │   │   ├── decode.rs
│           │   │   ├── apply.rs
│           │   │   └── fixtures.rs
│           │   ├── skills/
│           │   │   ├── mod.rs
│           │   │   ├── decode.rs
│           │   │   ├── apply.rs
│           │   │   └── fixtures.rs
│           │   ├── tasks/
│           │   │   ├── mod.rs
│           │   │   ├── decode.rs
│           │   │   ├── apply.rs
│           │   │   └── fixtures.rs
│           │   └── social/
│           │       ├── mod.rs
│           │       ├── decode.rs
│           │       ├── apply.rs
│           │       └── fixtures.rs
│           ├── outbound/
│           │   ├── mod.rs
│           │   ├── envelope.rs
│           │   ├── auth/
│           │   │   ├── mod.rs
│           │   │   ├── encode.rs
│           │   │   └── tests.rs
│           │   ├── movement/
│           │   │   ├── mod.rs
│           │   │   ├── encode.rs
│           │   │   └── tests.rs
│           │   └── gameplay/
│           │       ├── mod.rs
│           │       ├── encode.rs
│           │       └── tests.rs
│           └── generated/
│               ├── mod.rs
│               └── wrapper_generated.rs
├── src/
│   ├── main.rs                                # target: under 30 lines
│   ├── lib.rs                                 # public crate facade only
│   ├── bootstrap/
│   │   ├── mod.rs
│   │   ├── config.rs
│   │   ├── plugins.rs
│   │   ├── schedule.rs
│   │   └── tests.rs
│   ├── runtime/
│   │   ├── mod.rs
│   │   ├── resources/
│   │   │   ├── mod.rs
│   │   │   ├── client.rs
│   │   │   ├── effects.rs
│   │   │   └── presentation.rs
│   │   ├── input/
│   │   │   ├── mod.rs
│   │   │   ├── keyboard.rs
│   │   │   ├── pointer.rs
│   │   │   ├── console.rs
│   │   │   └── tests.rs
│   │   ├── update/
│   │   │   ├── mod.rs
│   │   │   ├── collect.rs
│   │   │   ├── apply.rs
│   │   │   └── ordering.rs
│   │   └── effects/
│   │       ├── mod.rs
│   │       ├── runner.rs
│   │       ├── transport.rs
│   │       ├── assets.rs
│   │       ├── audio.rs
│   │       └── debug.rs
│   ├── adapters/
│   │   ├── mod.rs
│   │   ├── websocket/
│   │   │   ├── mod.rs
│   │   │   ├── port.rs
│   │   │   ├── wasm.rs
│   │   │   ├── native.rs
│   │   │   ├── inbox.rs
│   │   │   └── tests.rs
│   │   ├── http/
│   │   │   ├── mod.rs
│   │   │   ├── port.rs
│   │   │   ├── wasm.rs
│   │   │   ├── native.rs
│   │   │   └── tests.rs
│   │   ├── audio/
│   │   │   ├── mod.rs
│   │   │   ├── port.rs
│   │   │   ├── wasm.rs
│   │   │   ├── silent.rs
│   │   │   └── tests.rs
│   │   ├── assets/
│   │   │   ├── mod.rs
│   │   │   ├── resolver.rs
│   │   │   ├── registry.rs
│   │   │   ├── url.rs
│   │   │   └── tests.rs
│   │   └── debug/
│   │       ├── mod.rs
│   │       ├── port.rs
│   │       ├── wasm.rs
│   │       ├── snapshot.rs
│   │       └── tests.rs
│   ├── scene/
│   │   ├── mod.rs
│   │   ├── model/
│   │   │   ├── mod.rs
│   │   │   ├── map.rs
│   │   │   ├── object.rs
│   │   │   ├── quad.rs
│   │   │   └── draw_list.rs
│   │   ├── decode/
│   │   │   ├── mod.rs
│   │   │   ├── descriptor.rs       # typed FlatBuffers resource conversion
│   │   │   ├── object.rs
│   │   │   ├── error.rs
│   │   │   └── tests.rs
│   │   ├── ordering/
│   │   │   ├── mod.rs
│   │   │   ├── compare.rs
│   │   │   ├── insert.rs
│   │   │   └── tests.rs
│   │   └── render/
│   │       ├── mod.rs
│   │       ├── ground.rs
│   │       ├── objects.rs
│   │       ├── entities.rs
│   │       └── portals.rs
│   ├── presentation/
│   │   ├── mod.rs
│   │   ├── root/
│   │   │   ├── mod.rs
│   │   │   ├── layout.rs
│   │   │   ├── input.rs
│   │   │   └── tests.rs
│   │   ├── world/
│   │   │   ├── mod.rs
│   │   │   ├── camera.rs
│   │   │   ├── background.rs
│   │   │   ├── entities.rs
│   │   │   ├── player.rs
│   │   │   ├── portal.rs
│   │   │   ├── vfx.rs
│   │   │   └── tests.rs
│   │   ├── sprite/
│   │   │   ├── mod.rs
│   │   │   ├── animation.rs
│   │   │   ├── frame.rs
│   │   │   ├── texture.rs
│   │   │   └── tests.rs
│   │   ├── hud/
│   │   │   ├── mod.rs
│   │   │   ├── desktop.rs
│   │   │   ├── mobile.rs
│   │   │   ├── status.rs
│   │   │   ├── quickbar.rs
│   │   │   ├── buttons.rs
│   │   │   └── tests.rs
│   │   ├── minimap/
│   │   │   ├── mod.rs
│   │   │   ├── model.rs
│   │   │   ├── projection.rs
│   │   │   ├── view.rs
│   │   │   └── tests.rs
│   │   ├── cursor/
│   │   │   ├── mod.rs
│   │   │   ├── view.rs
│   │   │   └── tests.rs
│   │   └── windows/
│   │       ├── mod.rs
│   │       ├── shared/
│   │       │   ├── mod.rs
│   │       │   ├── frame.rs
│   │       │   ├── tabs.rs
│   │       │   ├── item_cell.rs
│   │       │   └── tests.rs
│   │       ├── character/
│   │       │   ├── mod.rs
│   │       │   ├── view.rs
│   │       │   ├── attributes.rs
│   │       │   ├── equipment.rs
│   │       │   ├── input.rs
│   │       │   └── tests.rs
│   │       ├── inventory/
│   │       │   ├── mod.rs
│   │       │   ├── view.rs
│   │       │   ├── grid.rs
│   │       │   ├── tooltip.rs
│   │       │   ├── input.rs
│   │       │   └── tests.rs
│   │       ├── skills/
│   │       │   ├── mod.rs
│   │       │   ├── view.rs
│   │       │   ├── tabs.rs
│   │       │   ├── grid.rs
│   │       │   ├── input.rs
│   │       │   └── tests.rs
│   │       ├── tasks/
│   │       │   ├── mod.rs
│   │       │   ├── view.rs
│   │       │   ├── list.rs
│   │       │   ├── detail.rs
│   │       │   ├── query.rs
│   │       │   ├── input.rs
│   │       │   └── tests.rs
│   │       ├── social/
│   │       │   ├── mod.rs
│   │       │   ├── team.rs
│   │       │   ├── friends.rs
│   │       │   ├── nearby.rs
│   │       │   └── tests.rs
│   │       ├── trade/
│   │       │   ├── mod.rs
│   │       │   ├── view.rs
│   │       │   ├── offer.rs
│   │       │   ├── input.rs
│   │       │   └── tests.rs
│   │       └── system/
│   │           ├── mod.rs
│   │           ├── view.rs
│   │           ├── settings.rs
│   │           └── tests.rs
│   └── legacy/                                  # deletion ledger; not a target module
│       ├── mod.rs
│       ├── json/                                # retired; no production path
│       │   ├── mod.rs
│       │   ├── world.rs
│       │   ├── commands.rs
│       │   └── tests.rs
│       └── panels/
│           ├── mod.rs
│           ├── character.rs
│           ├── inventory.rs
│           ├── skills.rs
│           └── tasks.rs
└── docs/
```

This tree is a destination, not a request to scaffold hundreds of empty files.
We create one complete folder at a time, move its responsibility and tests, then
delete the old implementation.

### Folder and file rules

- Every domain/component/adapter is a folder containing `mod.rs`.
- `mod.rs` declares children and re-exports the intentionally public API only;
  it contains no algorithms and should normally stay below 80 lines.
- One leaf file owns one reason to change: model, event, reducer/update,
  projection, adapter, or test scenario. These do not share a large `common.rs`.
- A production leaf file has a 250-line target and a 400-line hard review limit.
  Generated FlatBuffers bindings are the only size exception.
- A folder exposes siblings through its facade. Callers do not reach into paths
  such as `inventory::reducer::private_helper`.
- Domain tests live under that domain's `tests/` folder and are split by
  behavior. Cross-domain scenarios live in the crate-level `tests/` directory.
- Platform variants are sibling files (`wasm.rs`, `native.rs`, `fake.rs`) behind
  the same port, rather than `cfg` branches mixed throughout business logic.
- No `utils`, `helpers`, `common`, or `misc` dumping-ground module. A shared
  abstraction must be named for the concept it owns.

## 5. Presentation adapter contract

Both presentation adapters bind immutable typed views and emit typed events:

- `game_render/` maps scene and actor projections to Bevy world ECS entities;
- `screen_ui/` maps UI projections to modular egui surfaces and records their
  source-coordinate geometry, paint role, interaction state, and input capture.

The screen adapter receives a projection and returns events; it does not own a
second mutable copy of the view model:

```rust
pub fn draw_inventory(
    ui: &mut egui::Ui,
    view: &InventoryView,
    trace: &mut UiTrace,
) -> Vec<UiEvent>;
```

It must not:

- read `WorldSnapshot` or `serde_json::Value` directly;
- send WebSocket bytes;
- mutate `UiModel`, movement, or authoritative world state;
- access global mutex inboxes;
- contain server command strings.

Screen-component tests invoke the adapter with deterministic source geometry,
inspect semantic trace nodes, inject pointer/keyboard intent, and assert typed
`UiEvent`s without a live server. World-render tests use a minimal Bevy `App`
and inspect stable world components without a GPU window.

## 6. Replaceable effect ports

Failable effects use narrow traits:

```rust
pub trait Transport {
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError>;
}

pub trait AssetResolver {
    fn resolve(&self, id: &AssetId) -> AssetLocation;
}

pub trait AudioSink {
    fn play(&mut self, id: &AssetId) -> Result<(), AudioError>;
}

pub trait DebugSink {
    fn publish(&mut self, value: &DebugProjection);
}
```

Time is data (`Frame { delta_ms }`), not a global clock hidden inside domain
logic. HTTP path/map results return as typed events. Native tests provide
recording, failing, and delayed implementations.

## 7. Runtime and renderer rules

Bevy is the scheduler and GPU/runtime integration layer:

- `ClientState` is one typed resource.
- input systems append `ClientEvent`s;
- one ordered update system applies events and emits `ClientEffect`s;
- effect systems execute I/O and enqueue typed result events;
- Bevy world systems read world projections;
- the egui screen pass reads UI projections, emits typed events for the next
  update boundary, and publishes explicit pointer/keyboard/wheel capture;
- world input runs only when the corresponding screen capture flag is false.

System ordering is explicit:

```text
CollectInput -> ApplyEvents -> RunEffects -> BuildProjection -> Render
```

WASM callback queues may remain `thread_local` inside adapter modules because
the browser invokes them outside Bevy systems. They cannot store domain state;
they only buffer typed transport results until the next drain.

## 8. Test and coverage contract

| Layer | Test style | Required line coverage |
|---|---|---:|
| `xlqy-core` | exhaustive unit/property contracts | >=97% |
| `xlqy-app` | reducer/scenario tests with fake effects | >=97% |
| `xlqy-wire` | one fixture for every union member and fallback | >=97% |
| scene decode/order | fixture + malformed input + ordering properties | 100% |
| presentation | pure screen adapter traces + headless Bevy world ECS | >=96% |
| platform adapters | native fake tests + WASM compile + Playwright smoke | thin enough for workspace >=96% |

Final gate: native whole-workspace line coverage >=96%, with no coverage-ignore
attributes. The remaining browser-only paths must be small and exercised by the
production E2E harness.

## 9. Migration slices

Every slice must keep native tests and `wasm32-unknown-unknown` compilation green.

### Slice 1: typed application shell

- create `xlqy-app` with `ClientState`, `ClientEvent`, `ClientEffect`, and
  `update`;
- move the tested `action_dispatch` behavior into typed effects;
- add recording/failing effect-runner tests;
- keep the current renderer connected through a compatibility facade.

### Slice 2: scene boundary

- move asset URL rules, scene JSON decoding, source quads, and painter ordering;
- decode JSON once into typed `MapScene`;
- prohibit `Value` in draw functions.

### Slice 3: movement controller

- move `Walker`, leash, checkpoint cadence, ack/rejection, and path lifecycle to
  `xlqy-app::movement`;
- test long walks, delayed acknowledgements, rejection, teleport, map change,
  and reconnect deterministically;
- leave the Bevy movement system as input/transform glue.

### Slice 4: typed runtime state

- replace gameplay `static LazyLock<Mutex<...>>` values with typed Bevy
  resources and adapter inboxes;
- remove `world_from_json` from the active FlatBuffers path;
- ensure snapshots cannot overwrite predicted position except through explicit
  correction/resync events.

### Slice 5: presentation adapters

- keep world actors, maps, overlays and VFX in `game_render/`;
- migrate HUD and windows to `screen_ui/` one whole surface at a time;
- each screen consumes a typed projection and emits `UiEvent`;
- remove the former Bevy UI owner after its egui contract and input gate pass.

### Slice 6: wire matrix and gates

- split `wire/decode.rs` by protocol domain;
- add a fixture for every `AnyS2c` and every `ClientCommand`;
- raise `wire`, `app`, presentation, then whole-workspace gates in that order.

## 10. Definition of done

- `main.rs` contains only configuration, plugin registration, and `app.run()`.
- No gameplay renderer accepts `serde_json::Value`.
- No UI component emits string verbs or writes the WebSocket.
- One owner exists for each state category in the ownership table.
- Full native workspace coverage is at least 96%; core/app/wire are at least
  97% each.
- WASM compilation and production E2E smoke tests pass.
- The legacy JSON bridge and old duplicated panels are deleted.
