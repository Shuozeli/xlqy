# Wire Protocol, Codegen & Data Architecture

## Pure-Rust FlatBuffers Toolchain (`Shuozeli/flatbuffers-rs` + `build_support/`)

All structured wire traffic — gameplay WebSockets, binary catalogues, and launcher distribution manifests — uses **FlatBuffers**. Rather than requiring contributors to install a matching system `flatc` C++ binary or vendoring the compiler source, crates pull [`flatc-rs-compiler`](https://github.com/Shuozeli/flatbuffers-rs) directly as a pinned Cargo `[build-dependencies]` git dependency.

- `build_support/flatc.rs` wraps `flatc_rs_compiler::build::Builder` and is invoked by Cargo `build.rs` scripts across `server/crates/shared`, `client/crates/wire`, and `dist/crates/xlqy-dist-core`.
- `flatc-rs-compiler` compiles `schema/*.fbs` in-process during `build.rs`, emits precise `cargo::rerun-if-changed` directives for transitive includes, and writes generated Rust bindings into `OUT_DIR` without rewriting unchanged files.

## Schema Layout (`schema/`)

```text
schema/
├── map.fbs                         # Compiled map metadata & obstacle formats
├── dist/
│   └── dist.fbs                    # Signed KeySet, ChannelPointer, Manifest, Blob entries
└── protocol/
    ├── protocol.fbs                # Root gameplay protocol entry point
    ├── wrapper.fbs                 # Top-level C2S / S2C frame envelopes
    ├── common.fbs                  # Enums (Gender, ClientKind, PkMode, channels, etc.)
    ├── snapshot.fbs                # Authoritative S2cWorldSnapshot & entity views
    ├── player.fbs                  # Login, character creation, stats, ascension
    ├── movement.fbs                # Walk/run/pathing & velocity sync
    ├── jump.fbs                    # Alt+click jump protocol
    ├── item.fbs                    # Inventory, equipment, shops, trade, vending
    ├── catalogue_storage.fbs       # Binary item/equipment catalogue storage
    ├── equipment_refine.fbs        # Refining & enhancement commands/views
    ├── equipment_upgrade.fbs       # Tier upgrades & equipment progression
    ├── npc.fbs                     # NPC dialogue, quests, shops
    ├── npc_task_mark.fbs           # Overhead ! / ? quest indicators
    ├── companions.fbs              # Pets, mounts, summons
    ├── assistant.fbs               # AI assistant (仙侣助手) config & stats
    ├── afk.fbs                     # AFK quests & offline settlement
    ├── welfare.fbs                 # Daily/weekly/season rewards, calendar, activity bar
    ├── map_resource.fbs            # Harvestable map objects & chests
    ├── player_log.fbs              # Player event/combat logs
    └── latency.fbs                 # Ping / RTT measurement
```

## Strict No-JSON-Serving Contract

Defined in [`AGENTS.md`](../../AGENTS.md) and enforced by automated tests:

| Boundary | Allowed Format | Prohibited |
|---|---|---|
| `/ws` gameplay WebSocket | Binary FlatBuffers frames only | WebSocket text frames, JSON |
| HTTP endpoints on game server | Plain health check / binary responses | `application/json`, `axum::Json`, `.json` assets |
| Web client & companion static trees | HTML, JS, CSS, WASM, PNG/WebP, binary `.bin` indexes/packs | `.json` files, `JSON.parse(` in shipped assets |
| Launcher distribution CDN | Signed `.xsg` FlatBuffers envelopes, raw binary blobs | JSON manifests/channels |
| Build inputs & durable storage (`data/`, SQLite) | Schema-versioned JSON declarations validated and converted into typed Rust structs at startup/build time | Passing raw/untyped JSON across network boundaries |

Unknown schema versions, malformed fields, and failed conversions always **fail closed**.

## `data/` vs. `assets/` Boundary

| Directory | Included in Open-Source Repo? | Read by Server? | Read by Clients? | Contents |
|---|---|---|---|---|
| `data/` | **Yes** | **Yes** | Build-time / packaged | Typed gameplay declarations & tables: `tasks/` (Task IR, objectives), `monsters/`, `items/` (`catalogue.fbs`, equipment, mounts), `skills/`, `maps/` (obstacle grids), `dialogues/`, `quests/`, `npcs/`, `pets/`, `dungeons/`, `i18n/`, `sprites/actor_sprites.json` (dimensions/anchor metadata only). |
| `assets/` | **No** (copyrighted art excluded) | **Never** | **Yes** (local or on-demand CDN) | Rendered sprite sheets, map tile images, UI textures, portraits, item icons, sound effects, music, and `asset-registry.json`. |

This boundary ensures:
1. The server can be built, tested, and deployed with zero art files (`server/deploy/online/deploy-online.sh` ships only the `server` binary + `data/`).
2. Original copyrighted visual/audio assets remain strictly outside the public repository.
