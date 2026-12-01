//! Source map name -> its static files on the site, generated at build time
//! from the typed map frames in `assets/maps` (build_support/nav_digests.rs):
//! the navigation file (`nav/<hash>.fbs`, a `WebMapNavDigest`), the full
//! typed map frame (`static/maps/<stem>.fbs`, an `S2cMapResource` the touch
//! renderer draws) and the mobile backdrop (`art/m/<stem>.webp`).

include!(concat!(env!("OUT_DIR"), "/package_map_files.rs"));

fn lookup(table: &'static [(&'static str, &'static str)], map: &str) -> Option<&'static str> {
    table
        .binary_search_by(|(name, _)| (*name).cmp(map))
        .ok()
        .map(|index| table[index].1)
}

/// The site-relative navigation file for `map`, if the package has it.
pub fn map_asset_path(map: &str) -> Option<&'static str> {
    lookup(PACKAGE_MAP_FILES, map)
}

/// The site-relative full typed map frame for `map`, if the package has it.
pub fn map_fbs_asset_path(map: &str) -> Option<&'static str> {
    lookup(PACKAGE_MAP_FBS_FILES, map)
}

/// The site-relative compressed mobile backdrop for `map`, if present.
pub fn map_bg_asset_path(map: &str) -> Option<&'static str> {
    lookup(PACKAGE_MAP_BG_FILES, map)
}
