//! File-size ratchet for production server Rust sources, plus bounded-mailbox
//! enforcement.
//!
//! Production leaf files under `server/crates/server/src` are capped at 1,000
//! lines. The files listed in `OVERSIZED_CEILINGS` predate that cap; each is
//! pinned at its current size and may only shrink. Every other production file,
//! including any newly created file, must stay at or below the cap. Test-only
//! files (`tests/`, `*_tests/`, `tests.rs`, `*_tests.rs`) are exempt.

use std::{collections::BTreeMap, fs, path::Path};

const PRODUCTION_LINE_CAP: usize = 1_000;

/// Pinned ceilings (lines) for pre-existing production files above the cap.
/// Lower a ceiling when its file shrinks; remove the entry once the file is
/// at or below the cap. Never raise a ceiling or add an entry.
const OVERSIZED_CEILINGS: &[(&str, usize)] = &[
    ("src/db.rs", 1_777),
    ("src/death_scripts.rs", 2_096),
    ("src/dungeon.rs", 1_427),
    ("src/equipment.rs", 2_012),
    ("src/guild.rs", 1_804),
    ("src/inventory.rs", 1_999),
    ("src/items.rs", 1_263),
    ("src/map_transport.rs", 1_213),
    ("src/passability.rs", 1_852),
    ("src/rewards/ambassador.rs", 1_147),
    ("src/session.rs", 24_110),
    ("src/session/assistant_exchange/mod.rs", 2_521),
    ("src/session/assistant_scenarios/driver.rs", 1_002),
    ("src/shop.rs", 1_377),
    ("src/snapshot.rs", 2_132),
    ("src/task_objectives.rs", 2_569),
    ("src/task_state.rs", 1_427),
    ("src/teleport.rs", 1_123),
    ("src/test_world_materializer.rs", 1_480),
    ("src/world.rs", 5_993),
    ("src/world/map_instance.rs", 1_790),
    ("src/ws.rs", 2_447),
];

fn rust_files(root: &Path, output: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(root).expect("read source directory") {
        let path = entry.expect("source entry").path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            rust_files(&path, output);
        } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
            output.push(path);
        }
    }
}

fn is_test_only(relative: &Path) -> bool {
    let in_tests_dir = relative.components().any(|part| {
        part.as_os_str()
            .to_str()
            .is_some_and(|name| name == "tests" || name.ends_with("_tests"))
    });
    let test_stem = relative
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem == "tests" || stem.ends_with("_tests"));
    in_tests_dir || test_stem
}

fn production_line_counts(manifest: &Path) -> BTreeMap<String, usize> {
    let mut files = Vec::new();
    rust_files(&manifest.join("src"), &mut files);
    files
        .into_iter()
        .filter_map(|path| {
            let relative = path.strip_prefix(manifest).unwrap().to_path_buf();
            if is_test_only(&relative) {
                return None;
            }
            let lines = fs::read_to_string(&path)
                .expect("read Rust source")
                .lines()
                .count();
            let key = relative.to_string_lossy().replace('\\', "/");
            Some((key, lines))
        })
        .collect()
}

#[test]
fn oversized_production_files_may_only_shrink() {
    // Arrange
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ceilings: BTreeMap<&str, usize> = OVERSIZED_CEILINGS.iter().copied().collect();

    // Act
    let counts = production_line_counts(manifest);

    // Assert
    let mut violations = Vec::new();
    for (path, lines) in &counts {
        match ceilings.get(path.as_str()) {
            Some(ceiling) if lines > ceiling => violations.push(format!(
                "{path}: {lines} lines exceeds its pinned ceiling of {ceiling}"
            )),
            None if *lines > PRODUCTION_LINE_CAP => violations.push(format!(
                "{path}: {lines} lines exceeds the {PRODUCTION_LINE_CAP}-line production cap"
            )),
            _ => {}
        }
    }
    assert!(
        violations.is_empty(),
        "split these files instead of growing them:\n{}",
        violations.join("\n")
    );
}

#[test]
fn pinned_ceilings_track_existing_oversized_files() {
    // Arrange
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));

    // Act
    let counts = production_line_counts(manifest);

    // Assert: a ceiling for a deleted, moved, or now-compliant file is stale
    // and must be removed so the ratchet cannot silently re-admit growth.
    let stale: Vec<String> = OVERSIZED_CEILINGS
        .iter()
        .filter(|(path, _)| {
            counts
                .get(*path)
                .is_none_or(|lines| *lines <= PRODUCTION_LINE_CAP)
        })
        .map(|(path, _)| (*path).to_owned())
        .collect();
    assert!(
        stale.is_empty(),
        "remove stale ceilings: {}",
        stale.join(", ")
    );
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
