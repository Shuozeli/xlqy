use std::{collections::BTreeMap, fs, path::Path};

fn rust_files(root: &Path, output: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(root).expect("read source directory") {
        let path = entry.expect("source entry").path();
        if path.is_dir() {
            rust_files(&path, output);
        } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
            output.push(path);
        }
    }
}

fn occurrences(source: &str, needle: &str) -> usize {
    source.match_indices(needle).count()
}

/// Files that only build scripts run: the package `build.rs` and every
/// workspace crate's `build.rs`, each `#[path = "..."]` module they include
/// and the submodule folder beside it. Build scripts read JSON declarations
/// by design and never ship in the game.
fn build_script_sources(manifest: &Path) -> Vec<std::path::PathBuf> {
    let mut scripts = vec![std::path::PathBuf::from("build.rs")];
    for entry in fs::read_dir(manifest.join("crates")).expect("read crates") {
        let script = entry.expect("crate entry").path().join("build.rs");
        if script.is_file() {
            scripts.push(script.strip_prefix(manifest).unwrap().to_path_buf());
        }
    }
    let mut sources = Vec::new();
    for script in scripts {
        let base = script.parent().unwrap_or(Path::new("")).to_path_buf();
        let build = fs::read_to_string(manifest.join(&script)).expect("read build.rs");
        sources.extend(
            build
                .lines()
                .filter_map(|line| line.trim().strip_prefix("#[path = \""))
                .filter_map(|rest| rest.split('"').next())
                .map(|path| normalize(&base.join(path))),
        );
        sources.push(script);
    }
    sources
}

/// `a/b/../c` → `a/c` without touching the file system.
fn normalize(path: &Path) -> std::path::PathBuf {
    let mut parts: Vec<&std::ffi::OsStr> = Vec::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                parts.pop();
            }
            std::path::Component::CurDir => {}
            other => parts.push(other.as_os_str()),
        }
    }
    parts.iter().collect()
}

/// Test-only modules kept as sibling files (`tests.rs`, `*_tests.rs`).
fn is_test_file(path: &Path) -> bool {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem == "tests" || stem.ends_with("_tests"))
}

/// The phone draws with its own scripts and hands them what to show as JSON, so
/// its files may build JSON. Reading it is another matter: see
/// `the_phone_reads_json_only_in_a_few_places`.
const PHONE: &str = "crates/godot-client/src";

/// Looks whether two files of the game are there before it starts; it only has
/// their names.
const NAMES_FILES_ONLY: &str = "crates/desktop-shell/src/content.rs";

#[test]
fn production_json_debt_can_only_decrease() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&manifest.join("src"), &mut files);
    rust_files(&manifest.join("crates"), &mut files);

    let build_sources = build_script_sources(manifest);
    let mut json_files = Vec::new();
    for path in files {
        let relative = path.strip_prefix(manifest).unwrap();
        if relative
            .components()
            .any(|part| part.as_os_str() == "tests")
        {
            continue;
        }
        if is_test_file(relative) || relative.starts_with(PHONE) {
            continue;
        }
        let build_only = build_sources.iter().any(|build| {
            relative == build.as_path() || relative.starts_with(build.with_extension(""))
        });
        if build_only {
            continue;
        }
        let source = fs::read_to_string(&path).expect("read Rust source");
        if relative == Path::new(NAMES_FILES_ONLY) {
            assert!(!source.contains("serde"), "{NAMES_FILES_ONLY} reads no JSON");
            continue;
        }
        if source.contains("serde_json") || source.contains(".json") {
            json_files.push(relative.to_path_buf());
        }
    }
    json_files.sort();
    // JSON is confined to build-generated declaration readers and test/debug
    // observation hooks. None of these values crosses the gameplay transport.
    assert_eq!(
        json_files,
        [
            Path::new("crates/testkit/src/field.rs").to_path_buf(),
            // Debug-simulation-only, bounded transport evidence; not gameplay data.
            Path::new("src/action_observation/web.rs").to_path_buf(),
            Path::new("src/game_render/mod.rs").to_path_buf(),
            Path::new("src/game_ui/screens/inventory/contract.rs").to_path_buf(),
            Path::new("src/main.rs").to_path_buf(),
            Path::new("src/platform/web/mod.rs").to_path_buf(),
            Path::new("src/presentation/manifests.rs").to_path_buf(),
            // window.xlqy_resource_probe(): installed only on debug-simulation /
            // render-report / resource-probe=1 pages, like the render report in
            // game_render/mod.rs; a test-only census, never gameplay data.
            Path::new("src/runtime/resource_probe/mod.rs").to_path_buf(),
            Path::new("src/screen_ui/assets.rs").to_path_buf(),
            Path::new("src/screen_ui/cursor/mod.rs").to_path_buf(),
        ],
        "JSON must remain in the declaration/debug allowlist",
    );

    let main = fs::read_to_string(manifest.join("src/main.rs")).unwrap();
    assert!(occurrences(&main, "serde_json") <= 11);
    assert!(!main.contains("starts_with('{')"));
    assert_eq!(occurrences(&main, "world_from_json"), 0);
    assert!(!main.contains("struct GameState"));
    assert!(!main.contains("Res<GameState>"));
    assert_eq!(occurrences(&main, "fetch_json"), 0);
    assert_eq!(occurrences(&main, "scene_json_path"), 0);
    assert_eq!(occurrences(&main, "attach_scene_objects"), 0);
    assert!(!main.contains("send_legacy"));
    assert!(!main.contains("LegacyCommand"));

    let manifests = fs::read_to_string(manifest.join("src/presentation/manifests.rs")).unwrap();
    assert!(occurrences(&manifests, "serde_json") <= 2);

    let all_allowed = json_files
        .iter()
        .map(|path| fs::read_to_string(manifest.join(path)).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        occurrences(&all_allowed, "serde_json") + occurrences(&all_allowed, ".json") <= 98,
        "JSON declaration and observation debt may only decrease",
    );
    for forbidden in [
        "application/json",
        "text/json",
        "axum::Json",
        "send_legacy",
        "world_from_json",
        "fetch_json",
    ] {
        assert!(
            !all_allowed.contains(forbidden),
            "forbidden serving boundary: {forbidden}"
        );
    }
}

/// Where the phone reads JSON, and how often. Everything but the test entry
/// reads into its own type.
const PHONE_JSON_READS: &[(&str, usize)] = &[
    // The entry for device tests; closed unless a test launch opens it.
    ("e2e_rpc.rs", 8),
    // What the error reports keep on the phone between two runs.
    ("error_report/budget.rs", 1),
    ("error_report/disk.rs", 1),
    ("error_report/worker.rs", 1),
    // What the build wrote into the app.
    ("godot_bridge/mod.rs", 1),
    ("world_overlays/skill_art.rs", 1),
];

#[test]
fn the_phone_reads_json_only_in_a_few_places() {
    // Arrange
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(PHONE);
    let mut files = Vec::new();
    rust_files(&root, &mut files);

    // Act
    let mut reads = Vec::new();
    let mut untyped = Vec::new();
    for path in files {
        let relative = path.strip_prefix(&root).unwrap();
        if is_test_file(relative) {
            continue;
        }
        let name = relative.to_string_lossy().replace('\\', "/");
        let source = fs::read_to_string(&path).expect("read Rust source");
        let count = occurrences(&source, "serde_json::from_");
        if count > 0 {
            reads.push((name.clone(), count));
        }
        let into_value = source.lines().any(|line| {
            line.contains("serde_json::from_") && line.contains("Value")
        });
        if into_value && name != "e2e_rpc.rs" {
            untyped.push(name);
        }
    }
    reads.sort();

    // Assert
    let allowed: Vec<_> = PHONE_JSON_READS
        .iter()
        .map(|(name, count)| ((*name).to_owned(), *count))
        .collect();
    assert_eq!(reads, allowed, "JSON must not become a way to pass game data");
    assert!(untyped.is_empty(), "read JSON into a type of its own: {untyped:?}");
}

/// `value["key"]` string-key indexing (the `serde_json::Value` access shape)
/// plus `.m[` indexing of the embedded `Skills { m: Value }` manifest. A file
/// can read JSON this way without ever naming `serde_json` or `.json`, which
/// the allowlist above cannot see.
fn json_value_accesses(source: &str) -> usize {
    let string_key_indexes = source
        .match_indices("[\"")
        .filter(|(index, _)| {
            // Indexing follows an expression (`value[`, `x][`, `f()[`);
            // `vec!["a"]` and `= ["a"]` are array literals.
            let indexes_expression = source[..*index]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | ']' | ')'));
            let key = &source[index + 2..];
            let end = key.find('"').unwrap_or(0);
            indexes_expression
                && end > 0
                && key[..end].chars().all(|c| c.is_alphanumeric() || c == '_')
                && key[end + 1..].starts_with(']')
        })
        .count();
    string_key_indexes + occurrences(source, ".m[")
}

/// Pinned JSON `Value` access debt per production file. The four files that
/// do not mention `serde_json` (vfx, vfx placement, skills and life-skill
/// views) read build-embedded manifests through `Skills.m` /
/// `ScreenAssets`; they are tracked here until PR-13 replaces those values
/// with typed declarations. Lower a count when it shrinks; never add a file.
const JSON_VALUE_ACCESS_DEBT: &[(&str, usize)] = &[
    ("src/game_render/mod.rs", 9),
    // Blind spot: `skills.m["presentations"][id]["stages"]...` every frame.
    ("src/game_render/vfx/mod.rs", 15),
    ("src/game_render/vfx/placement.rs", 3),
    ("src/main.rs", 21),
    ("src/presentation/manifests.rs", 17),
    ("src/screen_ui/assets.rs", 2),
    ("src/screen_ui/cursor/mod.rs", 12),
    ("src/screen_ui/life_skill/view.rs", 1),
    ("src/screen_ui/skills/view.rs", 7),
];

#[test]
fn json_value_access_debt_can_only_decrease() {
    // Arrange
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&manifest.join("src"), &mut files);
    rust_files(&manifest.join("crates"), &mut files);
    let build_sources = build_script_sources(manifest);
    let pinned: BTreeMap<&str, usize> = JSON_VALUE_ACCESS_DEBT.iter().copied().collect();

    // Act
    let mut measured = BTreeMap::new();
    for path in files {
        let relative = path.strip_prefix(manifest).unwrap();
        let in_tests_dir = relative
            .components()
            .any(|part| part.as_os_str() == "tests");
        let build_only = build_sources.iter().any(|build| {
            relative == build.as_path() || relative.starts_with(build.with_extension(""))
        });
        if in_tests_dir || is_test_file(relative) || build_only {
            continue;
        }
        let accesses = json_value_accesses(&fs::read_to_string(&path).expect("read Rust source"));
        if accesses > 0 {
            measured.insert(relative.to_string_lossy().replace('\\', "/"), accesses);
        }
    }

    // Assert
    let grown: Vec<String> = measured
        .iter()
        .filter(|(path, count)| **count > pinned.get(path.as_str()).copied().unwrap_or(0))
        .map(|(path, count)| format!("    (\"{path}\", {count}),"))
        .collect();
    assert!(
        grown.is_empty(),
        "JSON Value access must not spread; decode into typed models instead:\n{}",
        grown.join("\n")
    );
}

#[test]
fn json_value_access_detector_sees_embedded_manifest_indexing() {
    // Arrange: the vfx shape that evaded the serde_json/.json text match.
    let source = "let stage = &skills.m[\"presentations\"][&id][\"stages\"][name];\n\
                  let typed = table[index];";

    // Act
    let accesses = json_value_accesses(source);

    // Assert: `.m[`, `["presentations"]`, `["stages"]`.
    assert_eq!(accesses, 3);
}
