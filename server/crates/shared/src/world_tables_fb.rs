//! Generated FlatBuffers bindings for the server-only compiled static world
//! and gameplay rules bundle (`data/world_tables.fbs`, identifier `"XWT1"`).

#![allow(warnings, clippy::all)]

include!(concat!(env!("OUT_DIR"), "/world_tables_generated.rs"));

pub use xlqy_3::world_tables::*;

/// Expected `WorldTables.schema_version`.
pub const WORLD_TABLES_SCHEMA_VERSION: u32 = 1;

/// Verify the `"XWT1"` file identifier, FlatBuffers structural integrity, and
/// schema version of a `data/world_tables.fbs` byte buffer.
pub fn verify_world_tables(bytes: &[u8]) -> Result<WorldTables<'_>, String> {
    if bytes.len() < 8 {
        return Err(format!(
            "world_tables buffer too short ({} bytes)",
            bytes.len()
        ));
    }
    if !world_tables_buffer_has_identifier(bytes) {
        return Err("world_tables buffer missing expected XWT1 file identifier".into());
    }
    let opts = flatbuffers::VerifierOptions {
        max_depth: 64,
        max_tables: 2_000_000,
        max_apparent_size: 1 << 30,
        ignore_missing_null_terminator: false,
    };
    let root = flatbuffers::root_with_opts::<WorldTables<'_>>(&opts, bytes)
        .map_err(|e| format!("invalid world_tables FlatBuffer: {e}"))?;
    if root.schema_version() != WORLD_TABLES_SCHEMA_VERSION {
        return Err(format!(
            "unsupported world_tables schema_version {}",
            root.schema_version()
        ));
    }
    Ok(root)
}
