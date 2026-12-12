//! File-size ratchet for production Rust sources.
//!
//! `client/AGENTS.md` caps production leaf files at 400 lines. The files
//! below predate that rule; each is pinned at its size when the ratchet was
//! introduced and may only shrink. Every other production file, including
//! any new one, must stay at or below the cap. Test-only files (`tests/`,
//! `tests.rs`, `*_tests.rs`) are not production leaf files and are exempt.

use std::{collections::BTreeMap, fs, path::Path};

const PRODUCTION_LINE_CAP: usize = 400;

/// Pinned ceilings (lines) for production files already above the cap.
/// Lower a ceiling when its file shrinks; remove the entry once the file is
/// at or below the cap. Never raise a ceiling or add an entry.
const OVERSIZED_CEILINGS: &[(&str, usize)] = &[
    ("crates/core/src/event.rs", 716),
    ("crates/core/src/model.rs", 557),
    ("crates/core/src/reduce.rs", 1542),
    ("crates/core/src/server_motion.rs", 421),
    ("crates/core/src/text.rs", 521),
    ("crates/core/src/view.rs", 1439),
    ("crates/core/src/world.rs", 828),
    ("crates/testkit/src/field.rs", 616),
    ("crates/testkit/src/plan.rs", 717),
    ("crates/testkit/src/source_geometry.rs", 428),
    ("crates/testkit/src/temporal.rs", 602),
    ("crates/testkit/src/trace.rs", 500),
    ("crates/testkit/src/ui_trace.rs", 1237),
    ("crates/wire/src/decode.rs", 6053),
    ("src/action_dispatch.rs", 553),
    ("src/game_render/actors/mod.rs", 1000),
    ("src/game_render/mod.rs", 1997),
    ("src/game_ui/screens/inventory/contract.rs", 599),
    ("src/main.rs", 1675),
    ("src/platform/web/mod.rs", 1111),
    ("src/screen_ui/inventory/view.rs", 540),
    ("src/screen_ui/root.rs", 569),
    ("src/screen_ui/social/view.rs", 1226),
    ("src/screen_ui/tasks/view.rs", 421),
    ("src/screen_ui/vending/mod.rs", 463),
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
    let in_tests_dir = relative
        .components()
        .any(|part| part.as_os_str() == "tests");
    let test_stem = relative
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem == "tests" || stem.ends_with("_tests"));
    in_tests_dir || test_stem
}

fn production_line_counts(manifest: &Path) -> BTreeMap<String, usize> {
    let mut files = Vec::new();
    rust_files(&manifest.join("src"), &mut files);
    rust_files(&manifest.join("crates"), &mut files);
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
