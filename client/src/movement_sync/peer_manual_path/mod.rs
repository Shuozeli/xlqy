mod model;
mod update;

#[cfg(any(not(target_arch = "wasm32"), test))]
pub(crate) use model::strict_source_query;
pub(crate) use model::PeerManualEvent;
pub(crate) use update::{apply_event, apply_frame, run_event, stand_event};

#[cfg(all(test, not(feature = "godot_host")))]
mod tests;
