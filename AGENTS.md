# XLQY project rules

These rules apply to the entire repository.

## No JSON serving

- Production servers must never return a JSON data structure over HTTP,
  WebSocket, WebTransport, TCP, gRPC, static asset routes, or compatibility
  endpoints.
- All structured network responses use the repository's generated FlatBuffers
  schemas. WebSocket gameplay accepts and emits binary frames only.
- Do not add `application/json`, `text/json`, `+json`, `axum::Json`, WebSocket
  text frames, `.json` asset serving, JSONP, or a JSON compatibility fallback.
- Unsupported, malformed, or not-yet-migrated data fails closed. It must not
  fall back to a legacy Canvas endpoint or silently reinterpret JSON.
- JSON is supported for declarations, configuration, build inputs, and
  versioned durable storage. Production readers must validate the declared
  schema/version and convert into typed runtime models before use. Servers must
  never serve those files or return their structures as game data. Network
  payloads remain generated FlatBuffers. Test-only reports may also be JSON.
- Any change to a network or static-file handler must keep the executable
  no-JSON-serving guard and ratchet tests passing.

Using JSON for declarations, configuration, or storage never permits JSON on a
serving boundary. Unknown versions, malformed values, and failed conversions
must fail closed rather than fall back to an untyped or compatibility path.
