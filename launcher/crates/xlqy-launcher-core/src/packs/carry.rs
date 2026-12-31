//! Packs of an installed version for the next one. Hardly an update touches
//! the pictures that the big packs are made from, and making those again
//! takes minutes, so a folder of packs is taken over when everything that it
//! is made from is the same in both versions.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use xlqy_dist_core::model::{EntryKind, Manifest};
use xlqy_dist_core::Hash;

use super::{fault, listing, Folder, Look, Shape, FOLDERS, INDEX_FILE, SUMS_FILE};
use crate::fsutil::{remove_tree, reuse_file};
use crate::launch::CONTENT_SUBDIR;
use crate::progress::Progress;
use crate::xsf::{self, SheetSpec};

/// All that decides the bytes of a folder of packs.
#[derive(PartialEq, Eq)]
struct Origin {
    sheets: Vec<SheetSpec>,
    pictures: BTreeMap<String, Hash>,
}

impl Origin {
    /// `None`: this folder is always made again.
    fn of(shape: Shape, version_dir: &Path, m: &Manifest) -> Option<Self> {
        let sheets = match shape {
            Shape::Sprites => xsf::declared_sheets(&version_dir.join(CONTENT_SUBDIR)).ok()?.0,
            Shape::Maps => Vec::new(),
            Shape::Small => return None,
        };
        let wanted = |path: &str| match shape {
            Shape::Sprites => sheets.binary_search_by(|sheet| sheet.path.as_str().cmp(path)).is_ok(),
            _ => xsf::is_map_image(path),
        };
        let pictures = m
            .entries
            .iter()
            .filter(|entry| entry.kind == EntryKind::File)
            .filter_map(|entry| Some((entry.path.strip_prefix(CONTENT_SUBDIR)?.strip_prefix("/assets/")?, entry.sha256?)))
            .filter(|(path, _)| wanted(path))
            .map(|(path, sha256)| (path.to_owned(), sha256))
            .collect();
        Some(Self { sheets, pictures })
    }
}

fn take(from: &Path, to: &Path) -> Result<usize> {
    let files = listing(from)?;
    // The list of packs last: without it the folder counts as not made.
    let order = files.keys().map(String::as_str).filter(|path| *path != INDEX_FILE).chain([SUMS_FILE, INDEX_FILE]);
    for path in order {
        let target = to.join(path);
        std::fs::create_dir_all(target.parent().context("no folder")?)?;
        reuse_file(&from.join(path), &target, true)?;
    }
    Ok(files.len())
}

/// Give `version_dir` the packs of `older` that would come out the same. A
/// folder that is not taken over is made as always; every byte of the packs
/// is checked at the first start of the new version.
pub(crate) fn carry_over(
    version_dir: &Path,
    m: &Manifest,
    older: &[(PathBuf, Manifest)],
    log: &(dyn Fn(&str) + Sync),
) {
    for Folder { path, shape, .. } in FOLDERS {
        let Some(origin) = Origin::of(shape, version_dir, m).filter(|origin| !origin.pictures.is_empty()) else {
            continue;
        };
        for (old_dir, old) in older {
            let from = old_dir.join(CONTENT_SUBDIR).join(path);
            if Origin::of(shape, old_dir, old).as_ref() != Some(&origin) || !this_format(&from, shape) {
                continue;
            }
            if !matches!(fault(&from, shape, Look::Quick, &Progress::default()), Ok(None)) {
                continue;
            }
            let to = version_dir.join(CONTENT_SUBDIR).join(path);
            match take(&from, &to) {
                Ok(count) => {
                    log(&format!("{path}: {count} files taken over from build {}", old.build_seq));
                    break;
                }
                Err(error) => {
                    log(&format!("{path}: not taken over: {error:#}"));
                    let _ = remove_tree(&to);
                }
            }
        }
    }
}

fn this_format(folder: &Path, shape: Shape) -> bool {
    std::fs::read_to_string(folder.join(INDEX_FILE)).is_ok_and(|index| shape.packs(&index).is_some())
}
