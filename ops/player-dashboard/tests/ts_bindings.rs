//! The page reads the report with TypeScript generated from the same schema
//! by the same flatc-rs revision as the server's Rust code. This test fails
//! when the committed TypeScript is stale. Regenerate it with
//! `UPDATE_TS_BINDINGS=1 cargo test --release --test ts_bindings`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use flatc_rs_compiler::codegen::TsCodeGenOptions;

const HEADER: &str = "// Generated from schema/ops/player_dashboard.fbs by flatc-rs\n\
// (ops/player-dashboard/tests/ts_bindings.rs). Do not edit.\n\n";

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// flatc-rs (this revision and its main branch on 2026-12-08) reads a
/// `[string]` element through one indirection too many: the `flatbuffers` npm
/// runtime's `__string(offset)` already follows the offset, so every element
/// decodes wrong. Upstream flatc emits the fixed form. Remove this patch when
/// `flatc_rs_still_needs_the_string_vector_patch` starts failing.
const STRING_VECTOR_BUG: &str =
    "this.bb!.__string(this.bb!.__indirect(this.bb!.__vector(this.bb_pos + offset) + index * 4), optionalEncoding)";
const STRING_VECTOR_FIX: &str = "this.bb!.__string(this.bb!.__vector(this.bb_pos + offset) + index * 4, optionalEncoding)";

fn raw() -> Vec<(PathBuf, String)> {
    let source = std::fs::read_to_string(manifest().join("../../schema/ops/player_dashboard.fbs")).unwrap();
    let compiled = flatc_rs_compiler::compile_single(&source).unwrap();
    let files =
        flatc_rs_compiler::generate_typescript_modules(&compiled.schema, &TsCodeGenOptions::default(), "player_dashboard")
            .unwrap();
    files.into_iter().map(|f| (PathBuf::from(&f.path), f.code)).collect()
}

fn generated() -> BTreeMap<PathBuf, String> {
    raw()
        .into_iter()
        .map(|(path, code)| (path, format!("{HEADER}{}", code.replace(STRING_VECTOR_BUG, STRING_VECTOR_FIX))))
        .collect()
}

#[test]
fn flatc_rs_still_needs_the_string_vector_patch() {
    // Act
    let patched = raw().iter().filter(|(_, code)| code.contains(STRING_VECTOR_BUG)).count();
    // Assert: Session.maps, Day.new_characters and Account.characters.
    assert_eq!(patched, 3, "flatc-rs changed its [string] reader: drop STRING_VECTOR_BUG/FIX if it is fixed");
}

fn committed(root: &Path) -> BTreeMap<PathBuf, String> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(path.strip_prefix(root).unwrap().to_path_buf(), std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    out
}

#[test]
fn typescript_bindings_match_the_schema() {
    // Arrange
    let root = manifest().join("web/src/generated");
    // Act
    let want = generated();
    // Assert
    if std::env::var_os("UPDATE_TS_BINDINGS").is_some() {
        let _ = std::fs::remove_dir_all(&root);
        for (path, content) in &want {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, content).unwrap();
        }
    }
    assert!(
        committed(&root) == want,
        "web/src/generated is stale: run UPDATE_TS_BINDINGS=1 cargo test --release --test ts_bindings"
    );
}
