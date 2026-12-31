use std::path::PathBuf;

#[path = "../../../build_support/flatc.rs"]
mod flatc;
#[path = "../../../build_support/i18n_catalog.rs"]
mod i18n_catalog;
#[path = "../../../build_support/i18n_text.rs"]
mod i18n_text;

/// Domains the server localizes per recipient (design §3.2).
const SERVER_DOMAINS: &[&str] = &[
    "glossary",
    "server.messages",
    "items.description",
    "skills.description",
    "tasks.text",
    "dialogue",
    "dialogue.choices",
    "script.messages",
    "script.choice_tables",
    "misc",
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../../build_support/flatc.rs");
    println!("cargo:rerun-if-changed=../../../build_support/i18n_catalog.rs");
    println!("cargo:rerun-if-changed=../../../build_support/i18n_text.rs");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    flatc::generate_wrapper(&manifest);
    let schema_dir = std::env::var("XLQY3_SCHEMA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| manifest.join("../../../schema/protocol"));
    flatc::generate_schema(&manifest, &schema_dir, "world_tables.fbs");
    // Translation declarations are validated fail-closed and compiled into a
    // static table; the server never reads or serves them as JSON at runtime.
    i18n_catalog::compile_for_build(
        &manifest.join("../../.."),
        SERVER_DOMAINS,
        "i18n_server_table.rs",
    );
}
