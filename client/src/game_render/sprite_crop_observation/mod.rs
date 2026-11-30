//! Test-only report data read from the actual Bevy sprite and decoded image.
//! This module observes the render state; it does not select frames or textures.

mod model;

pub(super) use model::observe;

#[cfg(test)]
mod tests;
