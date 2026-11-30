#[cfg(any(not(target_arch = "wasm32"), test))]
use xlqy_core::remote_presentation::ManualPathRequest;
use xlqy_core::remote_presentation::{ManualPathReply, ManualPlayerRun, ManualPlayerStand};

pub(crate) enum PeerManualEvent {
    Run(ManualPlayerRun),
    Stand(ManualPlayerStand),
    PathReply(ManualPathReply),
}

/// A peer's original Run must use source FindPath semantics. The ordinary
/// local-click path request retains its older compatibility fallback. Only
/// the native HTTP adapter still builds this query; sockets carry it typed.
#[cfg(any(not(target_arch = "wasm32"), test))]
pub(crate) fn strict_source_query(request: &ManualPathRequest, encoded_map: &str) -> String {
    format!(
        "map={encoded_map}&start_x={}&start_y={}&end_x={}&end_y={}&mounted={}&strict_source=true",
        request.start.x,
        request.start.y,
        request.destination.x,
        request.destination.y,
        request.mounted,
    )
}
