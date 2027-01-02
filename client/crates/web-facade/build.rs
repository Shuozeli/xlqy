//! Compile the typed map frames (`assets/maps/*.fbs`, the graphical client's
//! package) — or fall back to prebuilt numeric navigation digests under
//! `data/maps/nav_digests/*.fbs` when `assets/` is absent (open-source
//! checkouts) — into slim content-hashed navigation files (`OUT_DIR/nav/*.fbs`,
//! copied to the static site by `web-companion/scripts/build-wasm.mjs`) and
//! the name → file table the facade looks maps up in. Also compile the
//! source map-transition traps (`data/maps/interactions`, an offline build
//! input) into a static portal table for 传送点 and cross-map routes; the page
//! never fetches or parses JSON.

use std::path::PathBuf;

#[path = "build_support/nav_digests.rs"]
mod nav_digests;
#[path = "build_support/portal_table.rs"]
mod portal_table;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    // The map frames are not in the public repository; XLQY_MAP_FRAMES names a
    // folder with them when the checkout has no `assets/`.
    println!("cargo:rerun-if-env-changed=XLQY_MAP_FRAMES");
    let assets_maps = std::env::var_os("XLQY_MAP_FRAMES")
        .map_or_else(|| manifest.join("../../../assets/maps"), PathBuf::from);
    let prebuilt_nav = manifest.join("../../../data/maps/nav_digests");
    let output = PathBuf::from(std::env::var("OUT_DIR").expect("out dir"));
    println!("cargo:rerun-if-changed=build_support/nav_digests.rs");
    println!("cargo:rerun-if-changed={}", assets_maps.display());
    println!("cargo:rerun-if-changed={}", prebuilt_nav.display());
    if assets_maps.is_dir() {
        nav_digests::write(
            &assets_maps,
            &output.join("nav"),
            &output.join("package_map_files.rs"),
        )
        .unwrap_or_else(|error| panic!("invalid typed map package: {error}"));
    } else {
        nav_digests::write_prebuilt(
            &prebuilt_nav,
            &output.join("nav"),
            &output.join("package_map_files.rs"),
        )
        .unwrap_or_else(|error| panic!("invalid prebuilt nav digests: {error}"));
    }
    let catalogue = manifest.join("../../../data/maps/interactions/catalogue.json");
    println!("cargo:rerun-if-changed={}", catalogue.display());
    portal_table::write(&catalogue, &output.join("portal_links.rs"))
        .unwrap_or_else(|error| panic!("invalid portal catalogue: {error}"));
}
