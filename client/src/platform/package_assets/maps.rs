//! Typed map name -> package file table generated from `assets/maps/*.fbs`.
//!
//! Each file is the exact size-prefixed `S2cMapResource` frame the retired
//! server `/map/{name}` route returned, so clients load it from the package.

include!(concat!(env!("OUT_DIR"), "/package_map_files.rs"));

/// The `assets/`-relative `.fbs` file for a source map name.
pub fn map_file(name: &str) -> Option<&'static str> {
    PACKAGE_MAP_FILES
        .binary_search_by(|(entry, _)| (*entry).cmp(name))
        .ok()
        .map(|index| PACKAGE_MAP_FILES[index].1)
}
