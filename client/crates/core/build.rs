//! Compiles the client UI translation declarations (`data/i18n/<locale>/
//! ui.*.json`) into a static table for `xlqy_core::i18n`. Validation fails
//! closed (see `build_support/i18n_catalog.rs`); no JSON ships in a client.

use std::path::PathBuf;

#[path = "../../../build_support/i18n_catalog.rs"]
mod i18n_catalog;
#[path = "../../../build_support/i18n_text.rs"]
mod i18n_text;

/// Client chrome (Bevy + egui) and the web page (served via the facade).
const CLIENT_DOMAINS: &[&str] = &["ui.client", "ui.web"];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../../build_support/i18n_catalog.rs");
    println!("cargo:rerun-if-changed=../../../build_support/i18n_text.rs");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    i18n_catalog::compile_for_build(
        &manifest.join("../../.."),
        CLIENT_DOMAINS,
        "i18n_client_table.rs",
    );
}
