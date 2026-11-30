//! Install-tree path rules (design §4.5): NFC, `/`-separated, relative, and
//! portable to Windows and case-insensitive macOS volumes. The release tool
//! and the launcher run the same checks.

use std::collections::HashMap;

use anyhow::{bail, Result};
use unicode_normalization::{is_nfc, UnicodeNormalization};

/// Longest accepted relative path, in bytes.
pub const MAX_PATH_BYTES: usize = 1024;

const WINDOWS_FORBIDDEN: &[char] = &['<', '>', ':', '"', '|', '?', '*', '\\'];
const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Unicode NFC form of `raw`.
pub fn to_nfc(raw: &str) -> String {
    raw.nfc().collect()
}

/// Validate one relative install path. The path must already be NFC.
pub fn validate_rel_path(path: &str) -> Result<()> {
    if path.is_empty() {
        bail!("empty path");
    }
    if path.len() > MAX_PATH_BYTES {
        bail!("path longer than {MAX_PATH_BYTES} bytes: {path}");
    }
    if !is_nfc(path) {
        bail!("path is not NFC-normalised: {path}");
    }
    if path.starts_with('/') {
        bail!("absolute path: {path}");
    }
    for component in path.split('/') {
        validate_component(component).map_err(|e| anyhow::anyhow!("{e} in path {path:?}"))?;
    }
    Ok(())
}

fn validate_component(component: &str) -> Result<()> {
    if component.is_empty() {
        bail!("empty component");
    }
    if component == "." || component == ".." {
        bail!("dot component {component:?}");
    }
    if let Some(c) = component
        .chars()
        .find(|c| c.is_control() || WINDOWS_FORBIDDEN.contains(c))
    {
        bail!("forbidden character {c:?}");
    }
    if component.ends_with('.') || component.ends_with(' ') {
        bail!("trailing dot or space in {component:?}");
    }
    let stem = component.split('.').next().unwrap_or("");
    if WINDOWS_RESERVED
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
    {
        bail!("Windows reserved name {component:?}");
    }
    Ok(())
}

/// Reject two paths that differ only by case (Windows and default macOS
/// volumes are case-insensitive).
pub fn check_case_collisions<'a>(paths: impl IntoIterator<Item = &'a str>) -> Result<()> {
    let mut seen: HashMap<String, &str> = HashMap::new();
    for path in paths {
        let folded = path.to_lowercase();
        if let Some(previous) = seen.insert(folded, path) {
            if previous != path {
                bail!("case-insensitive path collision: {previous:?} vs {path:?}");
            }
            bail!("duplicate path {path:?}");
        }
    }
    Ok(())
}

/// Resolve a symlink target relative to the link's own directory and return
/// the in-tree path it points to. Absolute targets and targets that escape the
/// tree root are rejected.
pub fn resolve_link(link_path: &str, target: &str) -> Result<String> {
    if target.is_empty() || target.starts_with('/') || target.contains('\\') || target.contains(':')
    {
        bail!("symlink {link_path:?} has non-relative target {target:?}");
    }
    if target.chars().any(char::is_control) {
        bail!("symlink {link_path:?} target has control characters");
    }
    let mut parts: Vec<&str> = link_path.split('/').collect();
    parts.pop();
    for component in target.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    bail!("symlink {link_path:?} -> {target:?} escapes the install tree");
                }
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        bail!("symlink {link_path:?} -> {target:?} points at the tree root");
    }
    Ok(parts.join("/"))
}

/// Fully resolve a symlink inside the tree, following intermediate in-tree
/// symlinks (e.g. macOS `Versions/Current`). `links` maps symlink path ->
/// target. Returns the final non-symlink path; never leaves the tree.
pub fn resolve_through_links(
    link_path: &str,
    target: &str,
    links: &std::collections::BTreeMap<String, String>,
) -> Result<String> {
    let mut current = resolve_link(link_path, target)?;
    'hops: for _ in 0..40 {
        let parts: Vec<&str> = current.split('/').collect();
        for i in 1..=parts.len() {
            let prefix = parts[..i].join("/");
            if let Some(next) = links.get(&prefix) {
                let base = resolve_link(&prefix, next)?;
                let rest = parts[i..].join("/");
                current = join(&base, &rest);
                continue 'hops;
            }
        }
        return Ok(current);
    }
    bail!("symlink {link_path:?} -> {target:?}: too many levels of links")
}

/// Join a mapping prefix and a relative path.
pub fn join(prefix: &str, rel: &str) -> String {
    match (prefix.is_empty(), rel.is_empty()) {
        (true, _) => rel.to_string(),
        (false, true) => prefix.to_string(),
        (false, false) => format!("{prefix}/{rel}"),
    }
}

/// Every strict ancestor directory of `path` (`a/b/c` -> `a`, `a/b`).
pub fn ancestors(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/')
        .map(move |(index, _)| &path[..index])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decomposed_input_normalises_to_nfc() {
        // Arrange: "é" as e + COMBINING ACUTE ACCENT (NFD).
        let decomposed = "data/caf\u{0065}\u{0301}.txt";

        // Act
        let normalised = to_nfc(decomposed);

        // Assert
        assert_eq!(normalised, "data/caf\u{00e9}.txt");
        assert!(validate_rel_path(&normalised).is_ok());
        assert!(validate_rel_path(decomposed).is_err());
    }

    #[test]
    fn chinese_paths_are_valid() {
        // Arrange
        let path = "data/maps/苗疆竹林.xmap";

        // Act
        let result = validate_rel_path(path);

        // Assert
        assert!(result.is_ok());
    }

    #[test]
    fn unsafe_paths_are_rejected() {
        // Arrange
        let bad = [
            "",
            "/abs",
            "a/../b",
            "./a",
            "a//b",
            "a\\b",
            "C:/x",
            "a/CON",
            "a/nul.txt",
            "a/b.",
            "a/b ",
            "a/\u{0007}",
            "a/what?",
        ];

        // Act
        let accepted: Vec<&str> = bad
            .iter()
            .copied()
            .filter(|p| validate_rel_path(p).is_ok())
            .collect();

        // Assert
        assert!(accepted.is_empty(), "accepted: {accepted:?}");
    }

    #[test]
    fn case_collisions_are_rejected() {
        // Arrange
        let paths = ["assets/A.png", "assets/a.png"];

        // Act
        let result = check_case_collisions(paths);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn symlink_inside_tree_resolves() {
        // Arrange
        let link = "app/X.app/Contents/Frameworks/F.framework/Versions/Current";

        // Act
        let resolved = resolve_link(link, "A").unwrap();

        // Assert
        assert_eq!(
            resolved,
            "app/X.app/Contents/Frameworks/F.framework/Versions/A"
        );
    }

    #[test]
    fn symlink_chain_through_versions_current_resolves() {
        // Arrange
        let mut links = std::collections::BTreeMap::new();
        links.insert("F.framework/Versions/Current".to_string(), "A".to_string());
        links.insert(
            "F.framework/F".to_string(),
            "Versions/Current/F".to_string(),
        );

        // Act
        let resolved =
            resolve_through_links("F.framework/F", "Versions/Current/F", &links).unwrap();

        // Assert
        assert_eq!(resolved, "F.framework/Versions/A/F");
    }

    #[test]
    fn symlink_escaping_tree_is_rejected() {
        // Arrange
        let link = "app/link";

        // Act
        let escaped = resolve_link(link, "../../etc/passwd");
        let absolute = resolve_link(link, "/etc/passwd");

        // Assert
        assert!(escaped.is_err());
        assert!(absolute.is_err());
    }
}
