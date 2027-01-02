//! File-size ratchet for production Rust sources in `xlqy3-shared`.
//!
//! Every production leaf file under `server/crates/shared/src` must stay at or
//! below `PRODUCTION_LINE_CAP` (1,000 lines). The files in `OVERSIZED_CEILINGS`
//! predate this ratchet; each is pinned at its current size and may only shrink.
//! Test-only files (`tests/`, `tests.rs`, `*_tests.rs`) are exempt.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const PRODUCTION_LINE_CAP: usize = 1_000;

/// Pinned ceilings (lines) for pre-existing production files above the cap.
/// Lower a ceiling when its file shrinks; remove the entry once the file is
/// at or below the cap. Never raise a ceiling or add an entry.
const OVERSIZED_CEILINGS: &[(&str, usize)] = &[
    ("src/formulas.rs", 1247),
    ("src/v3/codec.rs", 1024),
    ("src/v3/config.rs", 1313),
];

fn rust_files(root: &Path, output: &mut Vec<PathBuf>) {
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
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ceilings: BTreeMap<&str, usize> = OVERSIZED_CEILINGS.iter().copied().collect();

    let counts = production_line_counts(manifest);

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
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let counts = production_line_counts(manifest);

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
