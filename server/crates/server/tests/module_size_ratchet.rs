//! Server architecture ratchet: prevents `session.rs` and `world.rs` from
//! growing back after modular extraction, and enforces bounded mailboxes.

use std::path::Path;

fn line_count(rel: &str) -> usize {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
        .lines()
        .count()
}

#[test]
fn server_monolith_files_stay_within_ratchet_ceiling() {
    let ceilings = [
        ("src/world.rs", 6_100),
        ("src/v3_service.rs", 320),
        ("src/v3_service/session_action.rs", 450),
        ("src/session.rs", 24_500),
    ];
    for (rel, max_lines) in ceilings {
        let actual = line_count(rel);
        assert!(
            actual <= max_lines,
            "{rel} grew to {actual} lines (ratchet ceiling: {max_lines}). Extract new logic into a dedicated submodule instead of growing the monolith."
        );
    }
}

#[test]
fn mailboxes_module_stays_bounded() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/world/mailboxes.rs");
    let source = std::fs::read_to_string(&path).expect("read mailboxes.rs");
    let code = source.split("#[cfg(test)]").next().unwrap_or(&source);
    assert!(
        !code.contains("unbounded_channel"),
        "src/world/mailboxes.rs must not use unbounded_channel"
    );
}
