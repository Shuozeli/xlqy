//! Browser/WebSocket callback inboxes. Platform adapters push typed events
//! here from outside the ECS; Bevy systems drain them in schedule order.

use bevy::math::Vec2;
use std::sync::{LazyLock, Mutex};
use xlqy_core::{MapResource, PathResponse};

use crate::{clock, movement_sync};

/// console commands pushed from window.xlqy_cmd(...)
pub(crate) static CMDS: LazyLock<Mutex<Vec<String>>> = LazyLock::new(|| Mutex::new(Vec::new()));
/// Ordered, ephemeral server-authored skill presentation events. These must
/// never be folded into the durable world snapshot: replaying a snapshot must
/// neither restart nor erase an in-flight visual graph.
pub(crate) static SKILL_PRESENTATION_INBOX: LazyLock<Mutex<Vec<xlqy_core::SkillPresentation>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
pub(crate) static SCREEN_FADE_INBOX: LazyLock<Mutex<Vec<xlqy_wire::ScreenFade>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
/// Ephemeral `S2cMapPresentation` / `S2cLevelUp` events in transport order,
/// drained by `game_render::vfx::advance_vfx`. Like skill presentations they
/// never fold into the durable world snapshot.
pub(crate) static MAP_PRESENTATION_INBOX: LazyLock<Mutex<Vec<xlqy_core::MapPresentationEvent>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));

/// The level-up MessageTip slot, written by `advance_vfx` and read and
/// dismissed by the screen UI tip.
pub(crate) static LEVEL_UP_TIP: LazyLock<Mutex<xlqy_core::map_presentation::LevelUpTip>> =
    LazyLock::new(Default::default);

/// Platform route for a decoded map presentation or level-up message.
pub(crate) fn route_map_presentation(event: xlqy_wire::S2cKind) {
    if let Some(event) = event.into_map_presentation() {
        MAP_PRESENTATION_INBOX.lock().unwrap().push(event);
    }
}
/// Preserve the transport order of typed routes and source Run/Stand packets.
/// They may arrive within one render frame, where splitting inboxes changes
/// whether a manual Run precedes or follows an Assistant reaffirmation.
pub(crate) enum MovementTransportEvent {
    Typed(xlqy_core::ActorMotionEvent),
    PeerManual(movement_sync::peer_manual_path::PeerManualEvent),
    LocalRun { destination: Vec2 },
}
pub(crate) static MOVEMENT_TRANSPORT_INBOX: LazyLock<Mutex<Vec<MovementTransportEvent>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
/// Other players' `S2cPlayerJump`, replayed by the remote presentation.
pub(crate) static REMOTE_JUMP_INBOX: LazyLock<Mutex<Vec<xlqy_core::jump::PlayerJump>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
pub(crate) static SERVER_TIME_INBOX: LazyLock<Mutex<Vec<u64>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
/// component-preview harness: when Some("<name>"), the app renders ONLY that one
/// UI component in isolation (blank canvas), for standalone development + tests.
/// Set via URL `?component=<name>` or `window.xlqy_component("<name>")`.
#[cfg(target_arch = "wasm32")]
pub(crate) static PREVIEW: LazyLock<Mutex<Option<String>>> = LazyLock::new(|| Mutex::new(None));
pub(crate) static CLOCK_COMMANDS: LazyLock<Mutex<Vec<clock::ClockCommand>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
/// UI state-machine event strings dispatched from the console (`xlqy_ui("toggle:Inventory")`).
pub(crate) static UI_INBOX: LazyLock<Mutex<Vec<String>>> = LazyLock::new(|| Mutex::new(Vec::new()));
/// Reassembly buffer for the fbs wire: the server frames each message as
/// `[u32 LE len][payload]`, and over WS the len + payload can arrive as separate
/// binary messages — so we accumulate a byte stream and drain complete frames.
#[cfg(target_arch = "wasm32")]
pub(crate) static RECV_BUF: LazyLock<Mutex<Vec<u8>>> = LazyLock::new(|| Mutex::new(Vec::new()));
/// Map descriptor fetched over HTTP from the fbs `/map/{name}` endpoint (A5),
/// drained into the terrain grid by `ws_drain`.
pub(crate) static MAP_INBOX: LazyLock<Mutex<Option<MapResource>>> =
    LazyLock::new(|| Mutex::new(None));
/// Authoritative movement acknowledgements. Accepted checkpoints only advance
/// the server leash; rejected checkpoints correct prediction immediately.
pub(crate) static MOVE_INBOX: LazyLock<Mutex<Vec<(u16, u16, bool)>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
/// HTTP pathfinding result. The server computes this from the same source
/// obstacle grid used by authoritative checkpoint validation.
pub(crate) static PATH_INBOX: LazyLock<Mutex<Option<PathResponse>>> =
    LazyLock::new(|| Mutex::new(None));
/// Platform callbacks enqueue typed pre-game session events here; the Bevy
/// update system remains the sole owner of the session state machine.
pub(crate) static SESSION_INBOX: LazyLock<Mutex<Vec<xlqy_app::SessionEvent>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
