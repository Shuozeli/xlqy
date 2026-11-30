//! Build-time projection of the source peel table (`m_PeelItem`) into a typed
//! Rust list. Only `build.rs` compiles this file; the game never reads the
//! declaration at runtime.

use std::fmt::Write as _;
use std::path::Path;

const SCHEMA_VERSION: u64 = 1;
const PEEL_TABLE: &str = "剥取";

/// Read `assets/data/gathering-tables.json`, validate its declared version and
/// the 剥取 table, and write the sorted target names to `output`.
pub fn write_typed_targets(source: &Path, output: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(source)
        .map_err(|error| format!("read {}: {error}", source.display()))?;
    let root: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| format!("parse {}: {error}", source.display()))?;
    if root["schema_version"].as_u64() != Some(SCHEMA_VERSION) {
        return Err(format!(
            "unsupported gathering table schema in {}",
            source.display()
        ));
    }
    let table = &root["tables"][PEEL_TABLE];
    if table["verb"].as_str() != Some(PEEL_TABLE) {
        return Err("gathering table 剥取 is missing or has the wrong verb".into());
    }
    let targets = table["targets"]
        .as_object()
        .ok_or("gathering table 剥取 has no targets object")?;
    let mut names = Vec::with_capacity(targets.len());
    for (name, level) in targets {
        if name.trim().is_empty() || name.contains(['"', '\\']) {
            return Err(format!("invalid peel target name {name:?}"));
        }
        if level
            .as_u64()
            .is_none_or(|level| level > u64::from(u8::MAX))
        {
            return Err(format!("invalid peel level for {name}"));
        }
        names.push(name.as_str());
    }
    if names.is_empty() {
        return Err("gathering table 剥取 has no targets".into());
    }
    names.sort_unstable();
    names.dedup();
    let mut code = String::from(
        "/// Source 剥取 table sections (monster display names), sorted for binary search.\n\
         pub(super) const PEEL_TARGETS: &[&str] = &[\n",
    );
    for name in names {
        writeln!(code, "    \"{name}\",").expect("write to String");
    }
    code.push_str("];\n");
    std::fs::write(output, code).map_err(|error| format!("write {}: {error}", output.display()))
}
