//! Immutable resources belong to the configured Pages/file origin.
mod resolve;
mod scene_images;
pub use resolve::{asset_url, is_v3_static_item_icon};
#[cfg(test)]
pub use resolve::map_url;
pub use scene_images::static_image_url;

#[cfg(test)]
mod scene_image_tests;
#[cfg(test)]
mod tests;
