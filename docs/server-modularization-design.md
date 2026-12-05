# XLQY server modularization design

> **2026-12-02:** Phases 2–6 below are superseded by
> [design/engine-framework.md](design/engine-framework.md), which keeps the
> state-ownership and transaction-ordering rules of this document but targets
> a reusable engine ([Shuozeli/realmkit](https://github.com/Shuozeli/realmkit)) plus the XLQY game layer.

Status: proposed

Last updated: 2026-08-16

## 1. Problem statement

The server currently contains about 95,000 lines of Rust. The largest files
are:

| File | Lines | Current responsibility |
|---|---:|---|
| `task_ir.rs` | 29,196 | Task catalogue, VM, host APIs, dialogue runtime, presentation and tests |
| `session.rs` | 18,610 | Login, ownership, transport loop, commands, transactions, timers, cross-player commits and projections |
| `world.rs` | 10,319 | Map state, entities, visibility, process registries, event queues and world tick behavior |
| `skills.rs` | 3,201 | Catalogue, validation, skill state and formulas |
| `grpc.rs` | 2,401 | gRPC mapping plus a duplicated authenticated session loop |

File size is a symptom. The architectural problems are:

1. `session.rs` owns unrelated responsibilities from transport framing through
   game-domain orchestration.
2. TCP, WebSocket and gRPC repeat the same timer/event/session loop.
3. Command handlers write encoded frames directly, which prevents typed unit
   testing without a fake writer.
4. Domain modules call back into `session`, and `world` also calls `session`,
   creating inverted dependencies.
5. Durable persistence, in-memory commit, public world publication and private
   response construction are interleaved in one transaction function.
6. Splitting only by line count would preserve all of these problems.

The goal is not to create many small files. The goal is to make state ownership
and dependency direction explicit, so a gameplay rule can be unit-tested
without starting a transport and a transport can run without duplicating game
logic.

## 2. Architectural rules

The target dependency direction is:

```text
transport adapters
        ↓
session application layer
        ↓
gameplay/task domain services
        ↓
world state ports + snapshot ports
        ↓
in-memory World + SQLite storage adapters
```

Rules:

- Transport code may decode/encode, authenticate transport credentials and
  send/receive messages. It must not implement gameplay.
- A connected character has exactly one `SessionDriver`, which is the only
  writer of that character's live `PlayerState`.
- Domain services accept typed inputs and return typed outcomes. They do not
  know about TCP writers, FlatBuffers frames, storage or Tokio channels.
- The application layer coordinates transactions, cross-owner operations,
  world publications and snapshots.
- Durable storage (SQLite) remains a recovery mirror. Domain behavior never
  waits for storage.
- Map/world publication happens only after the in-memory command commit.
- `mod.rs` files export components; they do not become new large
  implementations.
- A module must not import its parent application layer. In particular,
  `task`, `combat` and `world` must not import `session`.

## 3. State ownership

| State | Owner | Persistence | Mutation rule |
|---|---|---|---|
| Connected player's `PlayerState` | `SessionDriver` | Asynchronous player snapshot | Single writer inside the owning session |
| Connection-local dialogue/fade/visibility | `SessionState` | None | Cleared on connection boundary |
| Maps, NPCs and floor items | `WorldState` | Currently process memory | Mutated through typed world commands |
| Party, trade invitation and proposals | Respective process service | Usually none | Service owns its invariants |
| Cross-player durable changes | Application coordinator | Explicit multi-owner commit where required | Prepare all owners, then commit or reject all |
| Stored player snapshot | `SnapshotSink` adapter | SQLite | Latest-wins mirror; never authoritative during a live session |
| Static catalogues | `GameCatalogues` | Files loaded at boot | Immutable after startup except explicitly documented source-order tables |

## 4. Target component layout

```text
crates/server/src/
├── app/
│   ├── mod.rs
│   ├── bootstrap.rs             # configuration, catalogue loading, listeners
│   └── world_tick.rs            # process-level scheduling only
│
├── transport/
│   ├── mod.rs
│   ├── wire.rs                  # SessionWire trait and typed errors
│   ├── tcp.rs
│   ├── websocket.rs
│   └── grpc.rs
│
├── session/
│   ├── mod.rs                   # stable public facade during migration
│   ├── driver.rs                # one shared authenticated event loop
│   ├── state.rs                 # SessionActor, receivers, visibility, deadlines
│   ├── lifecycle.rs             # login, lobby, admission, disconnect, trust mode
│   ├── transaction.rs           # command transaction and commit ordering
│   ├── publication.rs           # staged world/private publications + rollback
│   ├── projection.rs            # StateUpdate, AttrUpdate, Inventory, task messages
│   ├── event/
│   │   ├── mod.rs
│   │   ├── combat.rs            # timer/NPC/PVP/skill/summon session events
│   │   ├── economy.rs           # vending and gold events
│   │   ├── task.rs              # remote recall/global item/task events
│   │   └── social.rs            # invitations and private session events
│   └── command/
│       ├── mod.rs               # exhaustive C2sMsg dispatcher
│       ├── movement.rs
│       ├── combat.rs
│       ├── inventory.rs
│       ├── economy.rs
│       ├── task.rs
│       └── social.rs
│
├── gameplay/
│   ├── mod.rs
│   ├── movement.rs
│   ├── combat/
│   │   ├── mod.rs
│   │   ├── attack.rs
│   │   ├── skill.rs
│   │   ├── death.rs
│   │   └── effects.rs
│   ├── item/
│   │   ├── mod.rs
│   │   ├── inventory.rs
│   │   ├── equipment.rs
│   │   ├── services.rs
│   │   └── crafting.rs
│   ├── economy/
│   │   ├── mod.rs
│   │   ├── shop.rs
│   │   ├── vending.rs
│   │   └── trade.rs
│   └── social/
│       ├── mod.rs
│       ├── party.rs
│       ├── guild.rs
│       ├── marriage.rs
│       └── relationship.rs
│
├── task/
│   ├── mod.rs
│   ├── catalogue.rs             # load/validate compiled task data
│   ├── state.rs                 # durable lifecycle and objectives
│   ├── dialogue.rs              # connection-local dialogue capability
│   ├── presentation.rs
│   ├── vm/
│   │   ├── mod.rs
│   │   ├── instruction.rs
│   │   ├── runtime.rs
│   │   └── value.rs
│   └── host/
│       ├── mod.rs
│       ├── player.rs
│       ├── item.rs
│       ├── world.rs
│       ├── social.rs
│       └── query.rs
│
├── world/
│   ├── mod.rs
│   ├── state.rs
│   ├── map.rs
│   ├── entity.rs
│   ├── visibility.rs
│   ├── registry.rs
│   └── event.rs
│
└── storage/
    ├── mod.rs
    ├── player_store.rs          # explicit synchronous boundary operations
    ├── sqlite.rs
    └── snapshot.rs              # nonblocking latest-wins worker
```

This is the target ownership map, not a requirement to create every empty file
up front. A directory is introduced only when real code moves into it.

## 5. Core application APIs

### 5.1 Transport-neutral wire

All playable transports adapt to one interface:

```rust
pub trait SessionWire {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn receive(&mut self) -> Result<Option<C2sMsg>, Self::Error>;
    async fn send(&mut self, messages: &[S2cMsg]) -> Result<(), Self::Error>;
}
```

The common driver owns the `tokio::select!` over inbound commands, combat
events, social/economy events and deadlines. TCP, WebSocket and gRPC no longer
own copies of that loop.

Transport-specific authentication may produce a `SelectedCharacter` first;
after that, every transport constructs the same `SessionDriver`.

### 5.2 Session actor

```rust
pub struct SessionActor {
    pub account: String,
    pub revision: i64,
    pub player: PlayerState,
    pub visibility: SessionVisibility,
    pub ownership: ConnectedCharacterOwnership,
}
```

Receiver channels and runtime deadlines belong in a sibling
`SessionRuntimeState`, keeping durable player fields separate from
connection-only scheduling state.

### 5.3 Typed command result

Handlers must stop writing FlatBuffers frames directly:

```rust
pub struct CommandOutcome {
    pub private_messages: Vec<S2cMsg>,
    pub publications: Vec<Publication>,
    pub database_actions: Vec<DatabaseAction>,
    pub actor_changed: bool,
}
```

The application transaction encodes only after commit. Task snapshot
coalescing becomes a typed list operation rather than parsing already encoded
frames back into `S2cMsg`.

### 5.4 Command context

The current handler passes more than a dozen mutable parameters. Replace that
surface with two explicit objects:

```rust
pub struct CommandContext<'a> {
    pub actor: &'a mut SessionActor,
    pub world: &'a SharedWorld,
    pub catalogues: &'a GameCatalogues,
}

pub struct CommandEffects {
    private_messages: Vec<S2cMsg>,
    publications: Vec<Publication>,
    database_actions: Vec<DatabaseAction>,
}
```

Handlers may stage effects but cannot publish them directly.

### 5.5 Transaction ordering

`CommandTransaction` owns the fixed ordering:

1. Clone the actor's pre-command durable state.
2. Run the typed command handler and stage effects.
3. Materialize task/objective changes.
4. Prepare cross-owner proposals and validate expected revisions.
5. Commit the authoritative in-memory actor and other prepared owners.
6. Enqueue ordinary storage snapshots or run an explicit multi-owner storage
   boundary where still required.
7. Publish map/world effects.
8. Send private typed responses.
9. On pre-commit error, restore the actor and roll back staged reservations.

Only this component knows the complete ordering.

## 6. Command families

The dispatcher remains exhaustive over `C2sMsg`, but delegates by bounded
context:

| Handler | Operations |
|---|---|
| `movement` | Run, Move, Stand, Sit, SetMount, MoveCommand, UsePortal |
| `combat` | Attack, UseSkill, SkillCommand, Revive, SetPkMode, Duel |
| `inventory` | Pickup, Equip, Unequip, UseItem, MoveItem, SplitItem, DropItem, ItemService, ItemCommand, Craft |
| `economy` | OpenShop, BuyItem, SellItem, TransferStoreGold, DiscardGold, VendingCommand, BuyVendingItem, TradeCommand |
| `task` | TalkToNpc, ResourceAction, DialogueResponse, ScreenFadeComplete, TaskCommand, QuestionCommand, legacy QuestAction, Ascend |
| `social` | Chat, Team*, Friend*, Guild*, Marry*, Divorce, SetPortrait, TopTenRequest |

Authentication/lobby commands and `Quit` remain in lifecycle/driver code, not
gameplay handlers.

## 7. Breaking dependency cycles

Known reverse dependencies must move before the final structure is enforced:

- `task_ir.rs -> session::clear_basic_attack`: move attack cancellation into
  `gameplay::combat::attack_state` and let both task hosts and session events
  depend on it.
- `world.rs -> session::clear_removed_npc_targets`: move target retirement into
  a combat/entity domain service.
- `world.rs -> session::commit_global_experience_to_all`: world tick should emit
  a typed event; an application coordinator performs the cross-player commit.
- Transport modules calling dozens of `session::*` free functions: replace
  with `SessionDriver::run` and lifecycle services.

After migration, dependency checks should reject imports from `gameplay`,
`task`, `world` or `storage` back into `session` or `transport`.

## 8. Migration plan

Every phase must compile and pass the production test suite. No schema change is
required.

### Phase 1: mechanical extraction from `session.rs`

Move code without changing behavior:

1. `projection.rs`: state, attribute, inventory, question and task message
   builders.
2. `lifecycle.rs`: restore/admit/register/unregister, lobby, creation, trust
   management and disconnect state.
3. `publication.rs`: publication structs, prepare/commit/reject/rollback logic.
4. `event/`: attack/skill/effect/NPC/PVP, economy and cross-player event
   advances.
5. Keep `session/mod.rs` re-exporting the old public API so transports continue
   compiling throughout this phase.

Expected result: the remaining original session command dispatcher is about
7,000 lines rather than 18,610.

### Phase 2: typed command effects

1. Replace encoded `Vec<u8>` response buffering with `Vec<S2cMsg>`.
2. Introduce `CommandEffects` and `Publication`.
3. Move transaction ordering into `transaction.rs`.
4. Add focused unit tests for commit, rollback, publication ordering and
   snapshot scheduling.

This phase is the key to making application behavior unit-testable.

### Phase 3: split the command dispatcher

Move one command family at a time. Each move must include:

- success behavior test;
- forged/stale input rejection test;
- no-partial-mutation test;
- correct snapshot/publication assertion when durable state changes.

The exhaustive top-level dispatcher must not use a wildcard arm. Declared but
unsupported operations must return an explicit typed rejection.

### Phase 4: one shared `SessionDriver`

1. Define `SessionWire`.
2. Move the authenticated `tokio::select!` into `driver.rs`.
3. Adapt TCP first, then WebSocket, then gRPC.
4. Delete duplicated transport event loops only after transport parity tests
   pass.

### Phase 5: split `world.rs`

Extract map/entity/visibility and process registries. Keep one `WorldState`
facade initially; do not introduce multiple locks until ownership and ordering
tests prove that it is safe.

### Phase 6: split `task_ir.rs`

Separate catalogue/load-time representation, VM runtime, dialogue capability,
host families and presentation. This is last because task host APIs currently
touch nearly every gameplay subsystem.

## 9. Test strategy

### Unit tests

- Domain modules: pure state transition and invariant tests.
- Command handlers: typed input → `CommandEffects`, using real domain services
  and lightweight state fixtures.
- Transaction component: commit/rollback/order/snapshot tests with a recording
  publication sink.
- Do not mock a second implementation of gameplay rules.

### Production integration tests

- Continue using the real compiled server harness.
- One transport parity suite should run the same scenario against TCP,
  WebSocket and gRPC adapters.
- Storage recovery tests remain operation-specific.

### Coverage targets

| Layer | Line target | Rationale |
|---|---:|---|
| Gameplay/task domain | 90% | Mostly deterministic state and rules |
| Session command/application | 80% | Typed transaction behavior after extraction |
| Storage adapters | 80% | Revision, fencing, retry and failure semantics |
| Transport adapters | No isolated percentage gate | Covered by parity/integration tests |
| Whole server | 80% after phases 1–4 | Current baseline is 63.03% |

Coverage percentage is not an acceptance criterion by itself. Every durable
operation needs invariant, rollback and recovery assertions.

## 10. File and API guardrails

- New implementation files should normally remain under 1,000 lines.
- `mod.rs` files should normally remain under 300 lines.
- Exceptions require a clear cohesive reason, such as generated code or a
  table-driven parser.
- No command handler may accept a transport writer.
- No gameplay module may call storage directly.
- No transport module may mutate `PlayerState` or `WorldState` directly.
- No wildcard arm is allowed in the exhaustive client command dispatcher.
- Cross-player operations must document owner, prepare, commit and rollback
  semantics.
- Each migration commit should be mechanical or behavioral, not both.

## 11. First implementation slice

The first safe slice should be:

1. Convert `session.rs` to `session/mod.rs` without behavior changes.
2. Extract `projection.rs` and add direct projection unit tests.
3. Extract `lifecycle.rs` while retaining facade re-exports.
4. Run 584 unit tests plus the real production E2E.
5. Measure coverage again before beginning transaction changes.

This slice reduces file size and establishes the directory boundary without
touching the high-risk command transaction semantics.

## 12. Implementation status

Started on 2026-08-16 as behavior-preserving Phase 1 extraction:

- Added `session/projection.rs` for state, attribute, inventory, friend-list,
  team-inspection and status-effect projections.
- Added `session/lifecycle.rs` for reconnect restoration, map/location
  validation, session preparation and disconnect persistence state.
- Kept `session.rs` as the compatibility facade and re-exported the existing
  transport-facing API. Converting it to `session/mod.rs` is deferred until the
  facade is smaller, avoiding a large rename-only diff during extraction.
- `cargo check -p xlqy3-server` passes with no new warnings.
- All 584 server unit tests pass after the extraction.
- The real production TCP E2E (on Redis at the time; storage is SQLite only
  since 2026-12) create → move → async snapshot → reconnect scenario passes
  after the extraction.

The next mechanical slice is admission/registration/trust lifecycle, followed
by publication prepare/commit/rollback types. Typed transaction behavior does
not begin until those moves pass the production E2E harness.
