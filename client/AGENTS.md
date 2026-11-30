# XLQY frontend architecture rules

The source of truth for the frontend refactor is
[`docs/frontend-module-design.md`](docs/frontend-module-design.md).

These rules apply to every change under this directory:

- Every domain, UI component, runtime concern, and external adapter is a folder
  module with a small `mod.rs` facade.
- Put model, event, update/reducer, projection, adapter, and behavior tests in
  separate, narrowly owned leaf files.
- Do not add new god files. Production leaf files target at most 250 lines and
  require architecture review above 400 lines. Generated FlatBuffers bindings
  are the exception.
- Do not create `utils`, `helpers`, `common`, or `misc` dumping grounds.
- Keep dependencies one-way: `core <- app <- platform`, with `wire` confined to
  FlatBuffers conversion. `core` and `app` must not depend on Bevy, egui,
  browser APIs, or generated FlatBuffers types.
- Bevy exclusively renders world-space content. egui exclusively renders
  screen-space UI. Code under `game_render/` must not import egui; production
  egui code belongs under `screen_ui/` and must not paint world entities.
- A screen has one renderer owner. When migrating a screen to `screen_ui/`,
  remove or disable its old `game_ui/` owner in the same change.
- `screen_ui/` is an adapter over typed projections, not another state model.
  It emits typed UI events and publishes explicit input-capture and semantic
  trace data for the world-input gate and test harness.
- UI components consume typed projections and emit typed events. They must not
  read JSON gameplay state, mutate authoritative state, or send network bytes.
- External failures enter through replaceable ports. Tests must cover success,
  failure, malformed input, and delayed/stale input without a live browser or
  server.
- Production runtime data paths must not use JSON. This includes network
  transport, map/scene/path resources, gameplay or UI state, commands,
  persistence payloads consumed by the client, and compatibility fallbacks.
  All such boundaries use generated FlatBuffers types and typed owned models.
- JSON is permitted only as an offline source/build input or as test-only
  observability output. It must never be fetched, parsed, accepted, or emitted
  by the production client as game data. Do not add a temporary JSON fallback;
  unsupported or malformed typed data must fail closed and visibly.
- Create and migrate one complete folder at a time, including tests, then remove
  the superseded implementation. Do not scaffold empty destination modules.
- Preserve the coverage contract: core/app/wire at least 97% and eventual full
  native workspace at least 96%, without coverage-ignore attributes.
