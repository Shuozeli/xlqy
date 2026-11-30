//! Selected Windows OpenTreasure rules. Staging has no publication side effects.

mod policy;
mod reward;

pub(crate) use policy::{authorize, Target};
pub(crate) use reward::{stage, Catalogues};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod reward_tests;
