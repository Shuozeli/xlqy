use std::env;
use std::path::{Path, PathBuf};

#[allow(dead_code)]
pub fn generate_wrapper(manifest: &Path) {
    let schema_dir = env::var("XLQY3_SCHEMA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| manifest.join("../../../schema/protocol"));
    generate_schema(manifest, &schema_dir, "wrapper.fbs");
}

/// Generate Rust code for `root_schema` (and everything it includes) inside
/// `schema_dir` via `flatc-rs-compiler` (`https://github.com/Shuozeli/flatbuffers-rs`).
#[allow(dead_code)]
pub fn generate_schema(_manifest: &Path, schema_dir: &Path, root_schema: &str) {
    assert!(
        schema_dir.is_dir(),
        "schema directory not found at {}",
        schema_dir.display()
    );
    let wrapper = schema_dir.join(root_schema);
    assert!(
        wrapper.is_file(),
        "wrapper schema not found at {}",
        wrapper.display()
    );
    flatc_rs_compiler::build::Builder::new()
        .schema(&wrapper)
        .include_dir(schema_dir)
        .gen_all()
        .rerun_if_env_changed("XLQY3_SCHEMA_DIR")
        .compile()
        .unwrap_or_else(|err| panic!("flatc-rs-compiler failed on {}: {err}", wrapper.display()));
}
