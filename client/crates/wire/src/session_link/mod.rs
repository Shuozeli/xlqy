//! Session link: decoded server frames → session events and the typed world.
//!
//! Every client (graphical native, graphical browser, text web facade) turns
//! the same decoded frames into the same `SessionEvent`s and merges the same
//! login baseline with the static catalogue. This used to live, duplicated,
//! in the Bevy binary's platform receive paths.

mod events;
mod lobby;
mod world_store;

pub use events::{session_event, ACTION_KIND_TRUST_MANAGE};
pub use lobby::{app_lobby_character, lobby_frame};
pub use world_store::{hydrate_from_catalogue, merge_baseline, CatalogueParts, WorldStore};

#[cfg(test)]
mod tests;
