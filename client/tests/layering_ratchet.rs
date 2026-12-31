//! Layering ratchet for the `xlqy-bevy` bin crate.
//!
//! `docs/client-reorganization-plan-2026-11-15.md` §2.1 sets one-way rules
//! between the bin's top-level modules. The current tree still violates them,
//! so this test pins today's count of each violation and only lets it fall:
//!
//! - `<layer> -> <root>`: a module reaching an item that lives in (or is
//!   re-exported from) the crate root through `crate::` or a `super::` chain
//!   that ends at the root, e.g. `crate::FBS_WORLD`,
//!   `crate::Walker`, `crate::apply_ui_event`. A layer missing from the
//!   baseline (for example a new `runtime/` module) must have none.
//! - forbidden module edges such as `platform -> screen_ui` or
//!   `game_render -> game_ui`.
//! - `game_render egui`: egui tokens under the world renderer.
//!
//! References are counted in production code only: `tests/` folders,
//! `tests.rs`/`*_tests.rs` files, inline `#[cfg(test)] mod … { … }` blocks and
//! `//` comment lines are skipped. `use crate::{a, b::c}` groups count every
//! top-level entry.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
};

const ROOT: &str = "<root>";

/// Pinned debt. Lower a count when it shrinks; delete an entry at zero.
/// Never raise a count or add an entry.
const BASELINE: &[(&str, &str, usize)] = &[
    // Crate-root references by layer.
    ("assistant", ROOT, 17),
    ("control_state", ROOT, 4),
    ("game_render", ROOT, 137),
    ("game_ui", ROOT, 2),
    ("movement_sync", ROOT, 7),
    ("music", ROOT, 3),
    // Includes `use super::{...}` from root-mounted `#[path]` modules (`net`).
    // 116, 2 and 4 before the native desktop client: a second platform beside
    // the web one that starts the same screens.
    ("platform", ROOT, 120),
    ("preparation_lifecycle", ROOT, 1),
    ("resource_presentation", ROOT, 3),
    ("screen_ui", ROOT, 43),
    // screen_ui reading world-side movement state through the root.
    ("screen_ui", "<root>::MapGrid", 3),
    ("screen_ui", "<root>::Walker", 3),
    // Forbidden module edges.
    ("game_render", "game_ui", 23),
    ("game_render", "screen_ui", 9),
    ("platform", "assistant", 15),
    ("platform", "game_render", 3),
    ("platform", "movement_sync", 7),
    ("platform", "screen_ui", 5),
    ("screen_ui", "platform", 2),
    // egui under the Bevy world renderer: none, and it must stay that way.
];

/// Module edges that §2.1 forbids. Counted pairs outside this list (and the
/// root rule) are legal dependencies and are not tracked.
const FORBIDDEN_EDGES: &[(&str, &str)] = &[
    ("platform", "screen_ui"),
    ("platform", "game_render"),
    ("platform", "movement_sync"),
    ("platform", "assistant"),
    ("game_render", "screen_ui"),
    ("game_render", "game_ui"),
    ("game_render", "observation"),
    ("screen_ui", "game_render"),
    ("screen_ui", "platform"),
    ("screen_ui", "movement_sync"),
];

/// Root items that screen_ui must stop reading directly (tracked by name).
const SCREEN_UI_WORLD_STATE: &[&str] = &["Walker", "MapGrid", "CastPreparation"];

fn rust_files(root: &Path, output: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(root).expect("read source directory") {
        let path = entry.expect("source entry").path();
        if path.is_dir() {
            rust_files(&path, output);
        } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
            output.push(path);
        }
    }
}

fn is_test_only(relative: &Path) -> bool {
    relative
        .components()
        .any(|part| part.as_os_str() == "tests")
        || relative
            .file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|stem| stem == "tests" || stem.ends_with("_tests"))
}

/// `mod name;` declarations in main.rs, mapped to the directory layer that
/// owns the file (`#[path = "platform/web/mod.rs"] mod net;` → `platform`).
fn root_modules(main: &str) -> (HashMap<String, String>, Vec<String>) {
    let mut modules = HashMap::new();
    let mut mounts = Vec::new();
    let mut pending_path: Option<String> = None;
    for line in main.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("#[path = \"") {
            let path = rest.split('"').next().unwrap_or_default();
            if let Some(directory) = path.strip_suffix("/mod.rs") {
                mounts.push(directory.to_owned());
            }
            pending_path = path.split('/').next().map(str::to_owned);
            continue;
        }
        let declaration = line
            .strip_prefix("pub(crate) mod ")
            .or_else(|| line.strip_prefix("pub mod "))
            .or_else(|| line.strip_prefix("mod "));
        if let Some(name) = declaration.and_then(|rest| rest.strip_suffix(';')) {
            let layer = pending_path.take().unwrap_or_else(|| name.to_owned());
            modules.insert(name.to_owned(), layer);
        } else if !line.starts_with("#[") {
            pending_path = None;
        }
    }
    (modules, mounts)
}

/// Production text of a source file without `//` comment lines and without
/// inline `#[cfg(test)] mod name { ... }` blocks.
fn production_text(source: &str) -> String {
    let mut output = String::new();
    let mut lines = source.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") {
            continue;
        }
        let test_module = (trimmed == "#[cfg(test)]" || trimmed.starts_with("#[cfg(all(test"))
            && lines.peek().is_some_and(|next| {
                let next = next.trim();
                (next.starts_with("mod ") || next.starts_with("pub(crate) mod "))
                    && next.ends_with('{')
            });
        if test_module {
            let mut depth = 0i32;
            for inner in lines.by_ref() {
                depth += inner.matches('{').count() as i32;
                depth -= inner.matches('}').count() as i32;
                if depth <= 0 && inner.contains('}') {
                    break;
                }
            }
            continue;
        }
        output.push_str(line);
        output.push('\n');
    }
    output
}

fn identifier(text: &str) -> &str {
    let end = text
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(text.len());
    &text[..end]
}

/// First path segment of each top-level entry in `{ ... }` (text starts after
/// the opening brace). Returns the segments and the text after the group.
fn group_heads(text: &str) -> (Vec<&str>, &str) {
    let mut heads = Vec::new();
    let mut depth = 0usize;
    let mut entry_start = Some(0usize);
    for (index, ch) in text.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' if depth == 0 => {
                if let Some(start) = entry_start {
                    heads.push(identifier(text[start..].trim_start()));
                }
                return (
                    heads.into_iter().filter(|head| !head.is_empty()).collect(),
                    &text[index + 1..],
                );
            }
            '}' => depth -= 1,
            ',' if depth == 0 => {
                if let Some(start) = entry_start {
                    heads.push(identifier(text[start..].trim_start()));
                }
                entry_start = Some(index + 1);
            }
            _ => {}
        }
    }
    (heads, "")
}

/// Heads of every path that resolves to the crate root: `crate::<head>` and,
/// for a file `depth` modules below the root, `super::` repeated `depth`
/// times. `{...}` groups after either prefix are expanded.
fn root_heads(text: &str, depth: usize) -> Vec<&str> {
    let mut heads = Vec::new();
    let mut rest = text;
    loop {
        let next_crate = rest.find("crate::");
        let next_super = rest.find("super::");
        let (index, is_crate) = match (next_crate, next_super) {
            (Some(c), Some(s)) if c < s => (c, true),
            (Some(c), None) => (c, true),
            (_, Some(s)) => (s, false),
            (None, None) => break,
        };
        let starts_path = !rest[..index]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == ':');
        rest = &rest[index..];
        let reaches_root = if is_crate {
            rest = &rest["crate::".len()..];
            true
        } else {
            let mut levels = 0;
            while let Some(after) = rest.strip_prefix("super::") {
                rest = after;
                levels += 1;
            }
            levels == depth
        };
        if !(starts_path && reaches_root) {
            continue;
        }
        if let Some(group) = rest.strip_prefix('{') {
            let (group_heads, after) = group_heads(group);
            heads.extend(group_heads);
            rest = after;
        } else {
            let head = identifier(rest);
            if !head.is_empty() {
                heads.push(head);
            }
        }
    }
    heads
}

/// Every `crate::<head>` reference in `text`, expanding `crate::{...}` groups.
#[cfg(test)]
fn crate_heads(text: &str) -> Vec<&str> {
    root_heads(text, usize::MAX)
}

/// Module depth below the crate root (`src/clock.rs` and
/// `src/game_render/mod.rs` are 1). `#[path]` mounts such as
/// `platform/web/mod.rs` (mounted as `net`) count from their mount point.
fn module_depth(relative: &Path, mounts: &[String]) -> usize {
    let text = relative.to_string_lossy().replace('\\', "/");
    let inside = text.strip_prefix("src/").unwrap_or(&text);
    let (base, below) = mounts
        .iter()
        .find_map(|mount| {
            inside
                .strip_prefix(mount.as_str())
                .and_then(|rest| rest.strip_prefix('/'))
                .map(|rest| (1, rest))
        })
        .unwrap_or((0, inside));
    let parts: Vec<&str> = below.split('/').collect();
    let module_parts = if parts.last() == Some(&"mod.rs") {
        parts.len() - 1
    } else {
        parts.len()
    };
    base + module_parts
}

fn file_layer(relative: &Path) -> Option<String> {
    let mut components = relative.components();
    if components.next()?.as_os_str() != "src" {
        return None;
    }
    let first = components.next()?.as_os_str().to_str()?;
    if first == "main.rs" {
        return None;
    }
    Some(first.trim_end_matches(".rs").to_owned())
}

fn measured_debt(manifest: &Path) -> BTreeMap<(String, String), usize> {
    let main = fs::read_to_string(manifest.join("src/main.rs")).expect("read main.rs");
    let (modules, mounts) = root_modules(&main);
    let mut files = Vec::new();
    rust_files(&manifest.join("src"), &mut files);

    let mut debt: BTreeMap<(String, String), usize> = BTreeMap::new();
    for path in files {
        let relative = path.strip_prefix(manifest).unwrap();
        if is_test_only(relative) {
            continue;
        }
        let Some(layer) = file_layer(relative) else {
            continue;
        };
        let text = production_text(&fs::read_to_string(&path).expect("read Rust source"));
        for head in root_heads(&text, module_depth(relative, &mounts)) {
            if head == "self" {
                continue;
            }
            match modules.get(head) {
                Some(target) if *target == layer => {}
                Some(target) => {
                    if FORBIDDEN_EDGES.contains(&(layer.as_str(), target.as_str())) {
                        *debt.entry((layer.clone(), target.clone())).or_default() += 1;
                    }
                }
                None => {
                    *debt.entry((layer.clone(), ROOT.to_owned())).or_default() += 1;
                    if layer == "screen_ui" && SCREEN_UI_WORLD_STATE.contains(&head) {
                        *debt
                            .entry((layer.clone(), format!("{ROOT}::{head}")))
                            .or_default() += 1;
                    }
                }
            }
        }
        if layer == "game_render" {
            let egui = text.matches("egui").count();
            if egui > 0 {
                *debt.entry((layer.clone(), "egui".to_owned())).or_default() += egui;
            }
        }
    }
    debt
}

#[test]
fn cross_layer_references_may_only_decrease() {
    // Arrange
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let baseline: BTreeMap<(String, String), usize> = BASELINE
        .iter()
        .map(|(from, to, count)| (((*from).to_owned(), (*to).to_owned()), *count))
        .collect();

    // Act
    let measured = measured_debt(manifest);

    // Assert
    let mut grown = Vec::new();
    for ((from, to), count) in &measured {
        let allowed = baseline
            .get(&(from.clone(), to.clone()))
            .copied()
            .unwrap_or(0);
        if *count > allowed {
            grown.push(format!("{from} -> {to}: {count} (allowed {allowed})"));
        }
    }
    let measured_table = measured
        .iter()
        .map(|((from, to), count)| format!("    (\"{from}\", \"{to}\", {count}),"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        grown.is_empty(),
        "layering debt grew; route through the owning module instead:\n{}\nmeasured:\n{measured_table}",
        grown.join("\n")
    );
}

#[test]
fn layering_parser_resolves_super_paths_that_reach_the_root() {
    // Arrange: `platform/web/mod.rs` is mounted at the root as `net`.
    let mounts = vec!["platform/web".to_owned()];
    let web = Path::new("src/platform/web/mod.rs");
    let nested = Path::new("src/game_render/vfx/mod.rs");
    let source = "use super::{FBS_WORLD, clock};\nfn f() { super::super::Walker::default(); }\n";

    // Act
    let from_web = root_heads(source, module_depth(web, &mounts));
    let from_nested = root_heads(source, module_depth(nested, &mounts));

    // Assert
    assert_eq!(from_web, ["FBS_WORLD", "clock"]);
    assert_eq!(from_nested, ["Walker"]);
}

#[test]
fn layering_parser_expands_crate_groups_and_skips_test_modules() {
    // Arrange
    let source = "use crate::{game_ui::skin, Walker, screen_ui::{a, b}};\n\
                  // crate::Ignored\n\
                  fn f() { crate::net::send(); crate::FBS_WORLD.lock(); }\n\
                  #[cfg(test)]\n\
                  mod tests {\n    use crate::Hidden;\n}\n";

    // Act
    let production = production_text(source);
    let heads = crate_heads(&production);

    // Assert
    assert_eq!(
        heads,
        ["game_ui", "Walker", "screen_ui", "net", "FBS_WORLD"]
    );
}
