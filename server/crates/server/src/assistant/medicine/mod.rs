//! Original Assistant.cpp AutoEatItem/GetItem policy. This produces an item-use
//! request, never applies healing or bypasses ordinary inventory validation.
mod adapter;
mod clock;
mod command;
mod model;
mod runtime;
mod select;

pub(crate) use adapter::observe;
pub(crate) use clock::MainLoopClock;
#[cfg(test)]
pub(crate) use model::Rule;
pub(crate) use model::{Config, Decision, ItemUse, Observation, Resource, Vitals};
pub(crate) use select::select;

#[cfg(test)]
mod tests;
