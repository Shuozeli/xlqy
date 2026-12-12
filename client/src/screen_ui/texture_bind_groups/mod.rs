//! egui texture bind groups, kept across frames.
//!
//! bevy_egui's `queue_bind_groups_system` creates a new bind group for every
//! egui texture (fonts, every UI image) on every frame; on WebGL that is
//! about a tenth of a slow PC's frame with only the HUD open. This replaces
//! it (single-texture mode only, the mode WebGL uses) with one that reuses a
//! texture's bind group while its GPU view and sampler are the same objects,
//! so the bind groups it hands to the egui pass are identical.
mod cache;
mod system;

pub(crate) use system::TextureBindGroupsPlugin;

#[cfg(test)]
mod tests;
