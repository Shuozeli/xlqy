mod model;
mod update;

pub(crate) use model::PeerManualEvent;
pub(crate) use update::{apply_event, apply_frame, run_event, stand_event};

#[cfg(all(test, not(feature = "godot_host")))]
mod tests;
