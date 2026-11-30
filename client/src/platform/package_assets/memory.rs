//! Package files already fetched for one request, keyed by relative path.

use std::collections::HashMap;
use std::sync::Arc;

use super::frames::DecodedSheet;
use super::{relative_path, AssetError, AssetReference, PackageRead, MAX_ASSET_BYTES};

#[derive(Default)]
pub struct MemoryPackage {
    files: HashMap<String, Arc<Vec<u8>>>,
    sheets: HashMap<String, Arc<DecodedSheet>>,
}

impl MemoryPackage {
    pub fn contains(&self, relative: &str) -> bool {
        self.files.contains_key(relative)
    }

    pub fn insert(&mut self, relative: String, bytes: Arc<Vec<u8>>) -> Result<(), AssetError> {
        if bytes.len() > MAX_ASSET_BYTES {
            return Err(AssetError::TooLarge);
        }
        self.files.insert(relative, bytes);
        Ok(())
    }

    /// Offer a decoded sheet; renderers crop it instead of decoding `read`.
    #[cfg(target_arch = "wasm32")]
    pub fn insert_sheet(&mut self, relative: String, sheet: Arc<DecodedSheet>) {
        self.sheets.insert(relative, sheet);
    }
}

impl PackageRead for MemoryPackage {
    fn read(&self, reference: AssetReference<'_>) -> Result<Vec<u8>, AssetError> {
        let relative = relative_path(reference)?;
        self.files
            .get(&relative)
            .map(|bytes| bytes.as_ref().clone())
            .ok_or(AssetError::MissingFile)
    }

    fn decoded_sheet(&self, reference: AssetReference<'_>) -> Option<Arc<DecodedSheet>> {
        self.sheets.get(&relative_path(reference).ok()?).cloned()
    }
}
