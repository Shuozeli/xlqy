//! Historical Bevy HUD contract retained while the renderer-neutral contract
//! is consumed by the egui owner. No production HUD entities are spawned here.

mod contract;

pub use contract::reference_contract_for;
