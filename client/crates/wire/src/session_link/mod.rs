//! Session link: decoded server frames → session events and the typed world.
//!
//! Every client (graphical native, graphical browser, text web facade) turns
//! the same decoded frames into the same `SessionEvent`s and merges the same
//! login baseline with the static catalogue. This used to live, duplicated,
//! in the Bevy binary's platform receive paths.

mod events;
mod lobby;
mod world_store;

pub use events::session_event;
pub use lobby::{app_lobby_character, lobby_frame};
pub use world_store::{hydrate_from_catalogue, merge_baseline, CatalogueParts, WorldStore};

impl crate::S2cKind {
    /// Replace prediction and pending movement even on the same map.
    pub fn is_placement(&self) -> bool {
        matches!(self, Self::EnterMap { .. })
            || matches!(self, Self::MoveAck(ack) if ack.kind == crate::MoveAckKind::Resync)
    }

    pub fn is_stale_placement(&self, current_map: &str) -> bool {
        matches!(self, Self::MoveAck(ack)
            if ack.kind == crate::MoveAckKind::Resync && ack.map_id != current_map)
    }
}

#[cfg(test)]
mod tests;
