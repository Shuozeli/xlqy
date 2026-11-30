//! Source map name -> navigation file on the static site (`nav/<hash>.fbs`,
//! a `WebMapNavDigest`), generated at build time from the typed map frames
//! in `assets/maps` (build_support/nav_digests.rs).

include!(concat!(env!("OUT_DIR"), "/package_map_files.rs"));

/// The site-relative navigation file for `map`, if the package has it.
pub fn map_asset_path(map: &str) -> Option<&'static str> {
    PACKAGE_MAP_FILES
        .binary_search_by(|(name, _)| (*name).cmp(map))
        .ok()
        .map(|index| PACKAGE_MAP_FILES[index].1)
}
