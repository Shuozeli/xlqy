//! Selected Windows OpenTreasure rules. Staging has no publication side effects.

pub(crate) mod lost_chest;
mod policy;
mod reward;

pub(crate) use lost_chest::{has_free_bag_slot, LOST_CHEST_NAME};
pub(crate) use policy::{authorize, has_valid_key, is_openable_chest, Target};
pub(crate) use reward::{stage, Catalogues};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod reward_tests;
