# Movement Protocol v2

This document defines the owning-player movement protocol after the Unreal
CharacterMovement-style redesign. The goal is to make the wire schema encode the
state-consistency rules directly, instead of relying on comments in the client.

## State ownership

The client keeps three separate movement cursors:

| Cursor | Owner | Source | May overwrite rendered position? |
| --- | --- | --- | --- |
| `predicted` | owning client | local input integration | yes, every frame |
| `confirmed` | server | movement ack/correction | correction only |
| `snapshot position` | server | initial/resync snapshot | only on initial load, map change, teleport, explicit resync |

The server keeps one authoritative session position, but normal development mode
accepts client checkpoints subject only to coarse movement-speed/leash policy.

## Wire streams

Movement is split into four explicit streams.

### 1. Own-player input stream

Client sends ordered `C2sMoveCommand` records. Every command has:

- `client_move_seq`: monotonically increasing per selected character session.
- `client_time_ms`: client's local monotonic-ish timestamp for diagnostics.
- `kind`: start, checkpoint, stop, teleport request, or cancel.
- `from` and `to`: client-predicted source world coordinates.
- `speed`: client-rendered source speed for this segment.
- `direction`: visual facing at the command boundary.
- `flags`: mounted/autopath/keyboard/click metadata.

The server never infers ordering from arrival time alone. If a command is older
than the newest accepted sequence, it is ignored or re-acked as stale.

### 2. Own-player server result stream

Server replies with `S2cMoveAck` for the owning client.

- `Ack` confirms one or more commands without snapping the client.
- `Correction` rejects or adjusts prediction and must snap/replay from the
  correction point.
- `Resync` explicitly replaces the movement cursor and is allowed to overwrite
  owning-player position.

The ack carries both `acked_client_move_seq` and `server_move_seq`.

### 3. Remote-player replication stream

Other visible clients receive `S2cEntityMovement`, not the owner-only ack.

Remote replication carries entity id, map, segment start/end, server sequence,
speed, direction, and movement state. Receivers interpolate/smooth this stream.

### 4. Snapshot/resync stream

`S2cWorldSnapshot` remains an initial/resync baseline. Its `kind` and
`session_revision` determine whether it may seed or replace local state.

Ordinary heartbeat frames carry no gameplay domains.

## Legacy mapping

The current schema has source-parity movement messages:

- `C2sMove`
- `C2sRun`
- `C2sStand`
- `S2cMoveResult`
- `S2cPlayerRun`
- `S2cPlayerStand`

These become compatibility-only messages. New Bevy/WASM code should use:

- `C2sMoveCommand`
- `S2cMoveAck`
- `S2cEntityMovement`

Legacy messages can be deleted only after both client and server no longer
encode or decode them in the Bevy path.

## Required invariants

1. `S2cWorldSnapshot(kind=Initial)` may seed `predicted` and `confirmed`.
2. `S2cWorldSnapshot(kind=Resync)` may replace `predicted` and `confirmed`.
3. `S2cHeartbeat` must not carry movement or other gameplay domains.
4. `S2cMoveAck(result=Ack)` updates `confirmed` only.
5. `S2cMoveAck(result=Correction|Resync)` updates both `predicted` and
   `confirmed`.
6. Remote entity movement never updates the owning player's movement cursor.
7. Movement sequence numbers are session-local and reset after selecting a
   character.

## Migration plan

1. Add `movement.fbs` and include it from `wrapper.fbs`.
2. Add v2 movement messages to `AnyC2s` / `AnyS2c`.
3. Extend shared `C2sMsg` / `S2cMsg` models with v2 movement variants.
4. Add server decode/encode for v2 messages while retaining legacy.
5. Change Bevy client to send `C2sMoveCommand` checkpoints.
6. Change Bevy client to consume `S2cMoveAck` as the only normal confirmed cursor
   source.
7. Change server broadcast to emit `S2cEntityMovement` for remote players.
8. Remove legacy Bevy movement usage.
