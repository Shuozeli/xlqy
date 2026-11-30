//! Entry computation: walk `dest=src` input mappings into a sorted,
//! validated list of files, directories and symlinks (design §3.3, §4.5).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};
use rayon::prelude::*;
use sha2::{Digest, Sha256};

use crate::paths::{
    ancestors, check_case_collisions, join, resolve_through_links, to_nfc, validate_rel_path,
};
use crate::Hash;

/// `dest` is the install-tree path the source is placed at (`""` = root).
#[derive(Clone, Debug)]
pub struct InputMapping {
    pub dest: String,
    pub src: PathBuf,
}

impl InputMapping {
    /// Parse `dest=src` (e.g. `content/assets=../assets`).
    pub fn parse(text: &str) -> Result<Self> {
        let (dest, src) = text.split_once('=').context("input must be DEST=SRC")?;
        let dest = to_nfc(dest.trim_matches('/'));
        if !dest.is_empty() {
            validate_rel_path(&dest)?;
        }
        Ok(Self {
            dest,
            src: PathBuf::from(src),
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScanOptions {
    /// File names skipped anywhere (e.g. `.DS_Store`).
    pub exclude_names: Vec<String>,
    /// Lower-case extensions that must not appear in content. Empty by
    /// default: JSON declarations inside opaque blobs are allowed (Q2); set
    /// `["json"]` to enforce a JSON-free install image instead.
    pub forbidden_extensions: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ScannedFile {
    pub path: String,
    pub src: PathBuf,
    pub size: u64,
    pub mode: u16,
    pub sha256: Hash,
}

#[derive(Clone, Debug)]
pub enum ScanItem {
    File(ScannedFile),
    Dir { path: String },
    Symlink { path: String, target: String },
}

impl ScanItem {
    pub fn path(&self) -> &str {
        match self {
            Self::File(f) => &f.path,
            Self::Dir { path } | Self::Symlink { path, .. } => path,
        }
    }
}

enum Raw {
    File { src: PathBuf, size: u64, mode: u16 },
    Symlink { target: String },
}

/// Scan all inputs. Output is sorted by path bytes and includes a `Dir` item
/// for every directory (walked or implied by a mapping prefix).
pub fn scan(inputs: &[InputMapping], options: &ScanOptions) -> Result<Vec<ScanItem>> {
    let mut raws: BTreeMap<String, Raw> = BTreeMap::new();
    let mut dirs: BTreeSet<String> = BTreeSet::new();
    for input in inputs {
        walk_input(input, options, &mut raws, &mut dirs)?;
    }
    for path in raws.keys().chain(dirs.clone().iter()) {
        for ancestor in ancestors(path) {
            dirs.insert(ancestor.to_string());
        }
    }
    for dir in &dirs {
        ensure!(
            !raws.contains_key(dir),
            "{dir:?} is both a directory and a file"
        );
    }
    let all_paths: BTreeSet<&str> = raws.keys().chain(dirs.iter()).map(String::as_str).collect();
    check_case_collisions(all_paths.iter().copied())?;
    let links: BTreeMap<String, String> = raws
        .iter()
        .filter_map(|(path, raw)| match raw {
            Raw::Symlink { target } => Some((path.clone(), target.clone())),
            Raw::File { .. } => None,
        })
        .collect();
    for (path, target) in &links {
        let resolved = resolve_through_links(path, target, &links)?;
        ensure!(
            all_paths.contains(resolved.as_str()) && !links.contains_key(&resolved),
            "symlink {path:?} -> {target:?} target is not in the install tree"
        );
    }
    let files: Vec<ScanItem> = raws
        .into_par_iter()
        .map(|(path, raw)| match raw {
            Raw::Symlink { target } => Ok(ScanItem::Symlink { path, target }),
            Raw::File { src, size, mode } => {
                let sha256 = hash_file(&src, size)?;
                Ok(ScanItem::File(ScannedFile {
                    path,
                    src,
                    size,
                    mode,
                    sha256,
                }))
            }
        })
        .collect::<Result<_>>()?;
    let mut items: Vec<ScanItem> = dirs
        .into_iter()
        .map(|path| ScanItem::Dir { path })
        .collect();
    items.extend(files);
    items.sort_by(|a, b| a.path().as_bytes().cmp(b.path().as_bytes()));
    Ok(items)
}

fn walk_input(
    input: &InputMapping,
    options: &ScanOptions,
    raws: &mut BTreeMap<String, Raw>,
    dirs: &mut BTreeSet<String>,
) -> Result<()> {
    let root_meta = fs::metadata(&input.src)
        .with_context(|| format!("input {} not found", input.src.display()))?;
    if root_meta.is_file() {
        ensure!(
            !input.dest.is_empty(),
            "a file input needs a destination path"
        );
        return insert_file(&input.dest, &input.src, &root_meta, options, raws);
    }
    if !input.dest.is_empty() {
        dirs.insert(input.dest.clone());
    }
    let walker = walkdir::WalkDir::new(&input.src)
        .follow_links(false)
        .follow_root_links(true)
        .sort_by_file_name();
    for entry in walker {
        let entry = entry?;
        if entry.depth() == 0 {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if options.exclude_names.iter().any(|n| n == name.as_ref()) {
            continue;
        }
        let rel = entry.path().strip_prefix(&input.src)?;
        let path = join(&input.dest, &rel_to_string(rel)?);
        validate_rel_path(&path)?;
        let file_type = entry.file_type();
        if file_type.is_dir() {
            dirs.insert(path);
        } else if file_type.is_symlink() {
            let target = fs::read_link(entry.path())?;
            let target = to_nfc(target.to_str().context("non-UTF-8 symlink target")?);
            insert_unique(raws, path, Raw::Symlink { target })?;
        } else if file_type.is_file() {
            let meta = entry.metadata()?;
            insert_file(&path, entry.path(), &meta, options, raws)?;
        } else {
            bail!("unsupported file type at {}", entry.path().display());
        }
    }
    Ok(())
}

fn insert_file(
    path: &str,
    src: &Path,
    meta: &fs::Metadata,
    options: &ScanOptions,
    raws: &mut BTreeMap<String, Raw>,
) -> Result<()> {
    validate_rel_path(path)?;
    let lower = path.to_lowercase();
    if let Some(ext) = options
        .forbidden_extensions
        .iter()
        .find(|ext| lower.ends_with(&format!(".{ext}")))
    {
        bail!("forbidden .{ext} file in content: {path}");
    }
    let raw = Raw::File {
        src: src.to_path_buf(),
        size: meta.len(),
        mode: file_mode(meta),
    };
    insert_unique(raws, path.to_string(), raw)
}

fn insert_unique(raws: &mut BTreeMap<String, Raw>, path: String, raw: Raw) -> Result<()> {
    ensure!(
        !raws.contains_key(&path),
        "path {path:?} provided by two inputs"
    );
    raws.insert(path, raw);
    Ok(())
}

fn rel_to_string(rel: &Path) -> Result<String> {
    let mut parts = Vec::new();
    for component in rel.components() {
        let text = component
            .as_os_str()
            .to_str()
            .with_context(|| format!("non-UTF-8 path {}", rel.display()))?;
        parts.push(to_nfc(text));
    }
    Ok(parts.join("/"))
}

/// 0755 when any execute bit is set, else 0644. Non-Unix build hosts have no
/// execute bits; Windows targets do not need them.
fn file_mode(meta: &fs::Metadata) -> u16 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 != 0 {
            return 0o755;
        }
    }
    let _ = meta;
    0o644
}

pub fn hash_file(path: &Path, expected_size: u64) -> Result<Hash> {
    let mut file = fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut total = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total += read as u64;
    }
    ensure!(
        total == expected_size,
        "{} changed size while scanning",
        path.display()
    );
    Ok(hasher.finalize().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_emits_sorted_dirs_files_symlinks_and_exec_bits() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("A/Versions/A")).unwrap();
        fs::write(root.join("A/Versions/A/lib"), b"lib").unwrap();
        fs::write(root.join("run"), b"#!/bin/sh").unwrap();
        fs::write(root.join(".DS_Store"), b"junk").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(root.join("run"), fs::Permissions::from_mode(0o755)).unwrap();
            std::os::unix::fs::symlink("A", root.join("A/Versions/Current")).unwrap();
        }
        let inputs = [InputMapping::parse(&format!("app={}", root.display())).unwrap()];
        let options = ScanOptions {
            exclude_names: vec![".DS_Store".into()],
            ..Default::default()
        };

        // Act
        let items = scan(&inputs, &options).unwrap();

        // Assert
        let paths: Vec<&str> = items.iter().map(ScanItem::path).collect();
        let mut sorted = paths.clone();
        sorted.sort();
        assert_eq!(paths, sorted);
        assert!(paths.contains(&"app"));
        assert!(!paths.iter().any(|p| p.ends_with(".DS_Store")));
        #[cfg(unix)]
        {
            assert!(items
                .iter()
                .any(|i| matches!(i, ScanItem::Symlink { path, target }
                if path == "app/A/Versions/Current" && target == "A")));
            assert!(items.iter().any(|i| matches!(i, ScanItem::File(f)
                if f.path == "app/run" && f.mode == 0o755)));
        }
    }

    #[cfg(unix)]
    #[test]
    fn escaping_symlink_is_rejected() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("../../etc/passwd", dir.path().join("evil")).unwrap();
        let inputs = [InputMapping::parse(&format!("app={}", dir.path().display())).unwrap()];

        // Act
        let result = scan(&inputs, &ScanOptions::default());

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn forbidden_extension_fails_closed() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.JSON"), b"{}").unwrap();
        let inputs = [InputMapping::parse(&format!("data={}", dir.path().display())).unwrap()];
        let options = ScanOptions {
            forbidden_extensions: vec!["json".into()],
            ..Default::default()
        };

        // Act
        let result = scan(&inputs, &options);

        // Assert
        assert!(result.is_err());
    }
}
