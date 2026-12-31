//! Compiles the client UI translation declarations (`data/i18n/<locale>/
//! ui.*.json`) into a static table for `xlqy_core::i18n`, and the numbers of
//! the 3.0 workshop from the server's rules into one for `xlqy_core::v3_ui`,
//! and where people, monsters and portals are for `xlqy_core::guide`.
//! Validation fails closed (see `build_support/i18n_catalog.rs` and
//! `build_support/v3_tables.rs`); no JSON ships in a client.

use std::path::PathBuf;

#[path = "build_support/guide_places.rs"]
mod guide_places;
#[path = "../../../build_support/i18n_catalog.rs"]
mod i18n_catalog;
#[path = "../../../build_support/i18n_text.rs"]
mod i18n_text;
#[path = "../../../build_support/v3_tables.rs"]
mod v3_tables;

/// Client chrome (Bevy + egui) and the web page (served via the facade).
const CLIENT_DOMAINS: &[&str] = &["ui.client", "ui.web"];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../../build_support/i18n_catalog.rs");
    println!("cargo:rerun-if-changed=../../../build_support/i18n_text.rs");
    println!("cargo:rerun-if-changed=../../../build_support/v3_tables.rs");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    i18n_catalog::compile_for_build(
        &manifest.join("../../.."),
        CLIENT_DOMAINS,
        "i18n_client_table.rs",
    );
    println!("cargo:rerun-if-changed=build_support/guide_places.rs");
    let output = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    guide_places::write(&manifest.join("../../.."), &output);
    v3_tables::compile_for_build(&manifest.join("../../.."), "v3_tables.rs");
}
