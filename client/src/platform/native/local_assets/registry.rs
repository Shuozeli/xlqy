use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use super::{AssetError, AssetReference, MAX_ASSET_BYTES};
use crate::package_assets::reference::{
    block_sheet_path, enlarged_sheet_path, safe_registry_id, safe_relative_path, sheet_path,
    static_path,
};
use crate::package_assets::PackageRead;

/// A checked view of one immutable package's `assets/` directory.
pub struct PackageAssets {
    root: PathBuf,
    registry: HashMap<String, PathBuf>,
}

impl PackageAssets {
    /// `entries` are generated from the versioned registry at build time.
    /// The spelling of every ID and path is checked up front. The files are
    /// looked at when they are read, on the reader's thread: looking at all
    /// 24,000 here held the first picture back for seconds on Windows.
    pub fn from_entries(root: &Path, entries: &[(&str, &str)]) -> Result<Self, AssetError> {
        let canonical_root = root.canonicalize().map_err(|_| AssetError::InvalidRoot)?;
        if !canonical_root.is_dir() {
            return Err(AssetError::InvalidRoot);
        }
        let mut package = Self {
            root: canonical_root,
            registry: HashMap::with_capacity(entries.len()),
        };
        for &(id, raw_path) in entries {
            safe_registry_id(id)?;
            let relative = safe_relative_path(raw_path)?;
            if package.registry.insert(id.to_owned(), relative).is_some() {
                return Err(AssetError::DuplicateId);
            }
        }
        Ok(package)
    }

    pub fn resolve(&self, reference: AssetReference<'_>) -> Result<PathBuf, AssetError> {
        let relative = match reference {
            AssetReference::RegistryId(id) => {
                safe_registry_id(id)?;
                self.registry.get(id).ok_or(AssetError::UnknownId)?.clone()
            }
            AssetReference::Static(path) => static_path(path)?,
            AssetReference::ActorSheet(category, id) => sheet_path(category, id)?,
            AssetReference::EnlargedActorSheet(category, id) => enlarged_sheet_path(category, id)?,
            AssetReference::BlockSheet(category, id) => block_sheet_path(category, id)?,
        };
        self.checked_file(&relative)
    }

    /// Re-check the path on each use so package files replaced after startup
    /// fail closed. The caller should run this blocking read outside the UI
    /// thread and install an immutable/read-only asset bundle.
    pub fn read(&self, reference: AssetReference<'_>) -> Result<Vec<u8>, AssetError> {
        let path = self.resolve(reference)?;
        let file = File::open(path).map_err(|_| AssetError::ReadFailed)?;
        if file.metadata().map_err(|_| AssetError::ReadFailed)?.len() > MAX_ASSET_BYTES as u64 {
            return Err(AssetError::TooLarge);
        }
        let mut bytes = Vec::new();
        file.take(MAX_ASSET_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| AssetError::ReadFailed)?;
        if bytes.len() > MAX_ASSET_BYTES {
            return Err(AssetError::TooLarge);
        }
        Ok(bytes)
    }

    pub fn read_uri(&self, uri: &str) -> Result<Vec<u8>, AssetError> {
        self.read(AssetReference::from_package_uri(uri)?)
    }

    fn checked_file(&self, relative: &Path) -> Result<PathBuf, AssetError> {
        let mut target = self.root.clone();
        for part in relative.components() {
            let Component::Normal(name) = part else {
                return Err(AssetError::InvalidReference);
            };
            target.push(name);
            let metadata = fs::symlink_metadata(&target).map_err(|_| AssetError::MissingFile)?;
            if metadata.file_type().is_symlink() {
                return Err(AssetError::Symlink);
            }
        }
        let canonical = target.canonicalize().map_err(|_| AssetError::MissingFile)?;
        if !canonical.starts_with(&self.root) {
            return Err(AssetError::OutsidePackage);
        }
        if !canonical.is_file() {
            return Err(AssetError::NotFile);
        }
        Ok(canonical)
    }
}

impl PackageRead for PackageAssets {
    fn read(&self, reference: AssetReference<'_>) -> Result<Vec<u8>, AssetError> {
        PackageAssets::read(self, reference)
    }
}
