//! Local, read-only package assets for the native client.
//!
//! Registry entries are typed build outputs supplied by the caller; this
//! module never parses a runtime JSON declaration. Without a local package,
//! `HttpPackage` reads the same relative files from the static asset origin.

mod bevy_reader;
#[cfg(test)]
mod build_aliases;
#[cfg(test)]
mod build_declaration;
mod egui_bytes;
mod http;
mod registry;

pub use crate::package_assets::{AssetError, AssetReference, MAX_ASSET_BYTES};
pub use bevy_reader::register_bevy_source;
pub use egui_bytes::register_egui_bytes_loader;
pub use http::HttpPackage;
pub use registry::PackageAssets;

#[cfg(test)]
mod tests;
