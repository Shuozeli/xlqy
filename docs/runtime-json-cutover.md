# Production data boundary

Status date: 2026-08-17

## Non-negotiable contract

XLQY uses FlatBuffers for structured production network payloads. JSON is the
supported human-editable declaration and build-input format.

JSON must not cross a production serving boundary. This includes:

- client/server commands and events;
- initial snapshots, resync, catalogue and periodic messages;
- map, scene-object, collision and pathfinding responses;
- gameplay/UI state and compatibility fallbacks;

JSON is allowed for configuration, declarations, and durable storage such as
the SQLite save when it is versioned and validated before becoming runtime state. A
durable JSON value is not a serving boundary: the server must decode it through
an explicit schema/version contract and convert it to a typed model before use.

Validated JSON declarations may be loaded by production processes. They are
configuration/source data, not a wire protocol: the server must never expose a
declaration file or serialize its JSON structure to a client. A declaration may
be projected into typed Rust state and encoded as FlatBuffers when it must cross
the network. Test reports may also emit JSON for automation.

Migration is fail-closed. A missing typed producer is an explicit error; it must
not silently fall back to JSON, placeholder text, or an ignored legacy command.

## Defects already confirmed

### Item presentation is end-to-end

- `SnapItem` now carries `definition_id`; `SnapItemDef` carries the same stable
  identity plus `visual_asset_id`.
- The client joins instance and catalogue records in typed state, then resolves
  `item-visual/<hash>` through the asset registry. The renderer no longer hides
  missing assets behind a two-character item-name fallback.
- 1,145 resolvable source visuals were decoded into self-contained PNG assets;
  16 catalogue visuals have no resolvable source state and remain explicit
  missing-asset cases.

Completed: schema, server snapshot projection, client decode/view projection,
asset routing, a source-locked all-1,145 audit, exhaustive live HTTP asset
verification, and representative rendered-inventory tests enforce this model.

### Profession naming lacked a source contract

- The selected original client uses exactly `释家`, `道家`, and `儒家`.
- The server snapshot and client enum bridge independently invented
  `佛门`, `道门`, and `儒门`.
- The renderer then translated those aliases back, hiding the broken wire data.

Completed: the server now owns the canonical display mapping, snapshot and
client decode tests assert all values, renderer alias repair is removed, and the
Playwright review rejects non-canonical profession labels.

## Production data inventory

| ID | Boundary | Current implementation | Required replacement | State |
|---|---|---|---|---|
| J01 | WebSocket gameplay | Binary FlatBuffers | Keep typed-only | done |
| J02 | Map descriptor | Size-prefixed `S2cMapResource`; dictionary-encoded tiles | Keep typed-only | done |
| J03 | Buildings/roads/trees | Typed ground/scene objects inside `S2cMapResource` | Keep typed-only | done |
| J04 | Pathfinding | Size-prefixed `S2cPathResponse` | Keep typed-only | done |
| J05 | Client world fallback | `WorldSnapshot` only; render/hotkeys/console read typed state | Keep typed-only | done |
| J06 | Client commands | Legacy JSON transport removed; unsupported verbs reject before transport | Add missing typed actions without fallback | done |
| J07 | Runtime UI manifests | Embedded JSON declaration parsed to `Value` | Keep as validated declaration; never fetch/serve it as JSON | accepted |
| J08 | Portrait lookup | Embedded `portrait-ids.json` declaration | Keep as validated declaration; never fetch/serve it as JSON | accepted |
| J09 | SQLite player save | Versioned JSON envelope | Keep JSON storage; add strict schema/version validation, migration fixtures and typed conversion | open |
| J10 | Server catalogues | Item/skill catalogues currently use generated FBS; other domains use declarations | JSON is allowed as the canonical declaration; project to typed state before serving | accepted |
| J11 | Asset registry/manifests | Strict startup-validated JSON declarations plus stable `/asset/{id}` access | Keep fail-closed declaration validation and prevent `.json` serving | done |
| J12 | Browser debug hooks | JSON strings for state/render | Test-only typed JS projection | open |

### Map source migration completed

All 92 map descriptors and scene layers are precompiled as size-prefixed
`S2cMapResource` FlatBuffers frames. Production startup validates and indexes
those frames by typed map name; request handling only clones the verified
binary. The former map manifest and per-map JSON files have been removed from
the production asset tree. The offline `xlqy-map-compiler` is the only owner of
the legacy extraction format.

### Item and skill catalogue migration completed

The 2,114 item definitions and 334 skill definitions are now stored as
size-prefixed `ItemCatalogueStorage` and `SkillCatalogueStorage` FlatBuffers.
Production startup verifies and projects those typed records; it has no item or
skill JSON decoder or fallback. Skill effects are represented as typed integer
key/value records instead of dynamic JSON values. The former production
`data/items/catalogue.json` and `data/skills/catalogue.json` files were removed;
`xlqy-catalogue-compiler` owns the offline conversion step.

### Asset registry declaration policy

The server may load `assets/asset-registry.json` and domain manifests as
validated declarations. There is no planned JSON-to-FlatBuffers migration for
these files. The serving contract must continue to reject `.json` paths and
JSON media types. Binary assets may remain reachable through approved stable
asset routes; direct-path removal is a separate asset-identity decision. The
startup loader rejects duplicate/empty IDs, invalid values, unsafe or escaping
paths, missing files, and conflicting aliases before any listener is bound.

The asset registry now requires a versioned local declaration envelope:
`{"format":"xlqy-asset-registry","schema_version":1,"entries":{...}}`.
Bare maps, unknown fields/versions, duplicate IDs and empty registries fail
closed. `tools/asset_registry_declaration.py` is the explicit offline migration
tool; runtime loading never guesses or silently upgrades a legacy map.
See [the protocol and data architecture doc](architecture/protocol-and-data.md).

## Removal order

1. Keep executable serving-boundary guards. JSON readers are reviewed and
   confined to declarations, local tooling, persistence migration, or tests.
2. **Completed:** J02-J04 moved together; malformed/missing FBS fails closed and
   the browser has no map/scene/path JSON decoder.
3. Remove J05 and make every renderer/hotkey consume typed projections.
4. Replace every J06 action, then delete the legacy transport method.
5. Validate J07-J08 declarations and ensure they are bundled rather than
   requested as `.json` resources.
6. Harden J09 with a versioned JSON envelope, strict validation and an explicit
   JSON-to-typed converter. Keep J10-J11 JSON declarations under the same
   validation rule.
7. Keep J12 JSON confined to external test/debug interfaces.

## Acceptance gates

- Browser network capture contains no game-data response with
  `application/json` and no `.json` asset request.
- WebSocket accepts/sends binary frames only.
- No production fallback constructs gameplay state from strings or untyped
  values.
- Every production JSON declaration is schema/shape validated before it is
  projected into typed runtime state.
- SQLite save values carry a supported schema version, fail closed on malformed
  or unknown data, and round-trip tests cover the last supported migration.
- Any stored/configured JSON that must cross the game network is first converted
  to a validated typed model and then encoded as the declared FlatBuffers root.
- Visual review fails on empty item visuals, non-canonical professions, missing
  scene objects, legacy actions, and browser console/network errors.
