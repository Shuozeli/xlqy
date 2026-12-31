use std::path::PathBuf;

#[path = "../../../build_support/flatc.rs"]
mod flatc;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../../build_support/flatc.rs");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let schema_dir = manifest.join("../../../schema/protocol");
    flatc::generate_schema(&manifest, &schema_dir, "script_catalogue.fbs");
}
