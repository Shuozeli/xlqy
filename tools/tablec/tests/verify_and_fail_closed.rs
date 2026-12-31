//! FlatBuffers verifier, manifest integrity, determinism, and fail-closed corruption tests.

use std::path::PathBuf;
use xlqy3_tablec::common::{fnv1a64, sha256_hex, WORLD_TABLES_SCHEMA_VERSION};
use xlqy3_tablec::{compile_data_dir, verify_world_tables};

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

#[test]
fn checked_in_world_tables_passes_verifier_and_manifest_pins() {
    let dir = data_dir();
    let fbs_path = dir.join("world_tables.fbs");
    let bytes = std::fs::read(&fbs_path).expect("read data/world_tables.fbs");

    let root = verify_world_tables(&bytes).expect("world_tables.fbs must verify");
    assert_eq!(root.schema_version(), WORLD_TABLES_SCHEMA_VERSION);

    let manifest = root.manifest().expect("manifest vector");
    assert_eq!(manifest.len(), 50, "expected 50 pinned static JSON sources");

    let mut prev = "";
    for i in 0..manifest.len() {
        let pin = manifest.get(i);
        let rel = pin.relative_path().expect("relative_path");
        assert!(rel > prev, "manifest must be strictly sorted: {prev} vs {rel}");
        prev = rel;

        let raw = std::fs::read(dir.join(rel))
            .unwrap_or_else(|e| panic!("missing source file {rel}: {e}"));
        assert_eq!(pin.byte_len(), raw.len() as u64, "byte_len mismatch for {rel}");
        assert_eq!(pin.fnv1a64(), fnv1a64(&raw), "fnv1a64 mismatch for {rel}");
        assert_eq!(
            pin.sha256().expect("sha256"),
            sha256_hex(&raw),
            "sha256 mismatch for {rel}"
        );
    }

    let strings = root.strings().expect("string pool");
    assert_eq!(strings.get(0), "", "string pool index 0 must be empty string");
}

#[test]
fn compiler_output_is_byte_for_byte_deterministic_and_in_sync() {
    let dir = data_dir();
    let on_disk = std::fs::read(dir.join("world_tables.fbs")).expect("read data/world_tables.fbs");
    let (compiled_a, report_a) = compile_data_dir(&dir).expect("compile A");
    let (compiled_b, report_b) = compile_data_dir(&dir).expect("compile B");

    assert_eq!(compiled_a, compiled_b, "compiler must be deterministic");
    assert_eq!(
        compiled_a, on_disk,
        "data/world_tables.fbs is out of sync with source JSON files"
    );
    assert_eq!(report_a.source_file_count, 50);
    assert_eq!(report_b.source_file_count, 50);
    assert!(
        report_a.flatbuffers_bytes < (report_a.total_json_bytes as usize) / 4,
        "FlatBuffers bundle should be significantly smaller than source JSON"
    );
}

#[test]
fn corrupted_buffers_fail_closed() {
    let bytes = std::fs::read(data_dir().join("world_tables.fbs")).expect("read world_tables.fbs");

    // 1. Empty buffer fails closed.
    assert!(verify_world_tables(&[]).is_err());

    // 2. Truncated buffer fails closed.
    assert!(verify_world_tables(&bytes[..64]).is_err());
    assert!(verify_world_tables(&bytes[..bytes.len() / 2]).is_err());

    // 3. Wrong file identifier fails closed.
    let mut bad_id = bytes.clone();
    bad_id[4..8].copy_from_slice(b"NOPE");
    assert!(verify_world_tables(&bad_id).is_err());

    // 4. Out-of-bounds root offset fails closed.
    let mut bad_root = bytes.clone();
    bad_root[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(verify_world_tables(&bad_root).is_err());

    // 5. All-zero payload with valid identifier fails closed.
    let mut zeroed = vec![0u8; 256];
    zeroed[4..8].copy_from_slice(b"XWT1");
    assert!(verify_world_tables(&zeroed).is_err());
}
