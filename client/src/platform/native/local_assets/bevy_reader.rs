use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};

use bevy::app::App;
use bevy::asset::io::{AssetReader, AssetReaderError, AssetSourceBuilder, PathStream, VecReader};
use bevy::asset::AssetApp;

use crate::package_assets::frames::{declared_rgba_bytes, DecodedSheet};
use crate::package_assets::sheet_cache::SheetCache;
use crate::package_assets::{
    relative_path, AssetError, AssetReference, PackageRead, PackageRequest, RequestError,
};

type SharedPackage = Arc<dyn PackageRead + Send + Sync>;

/// Decoded package sheets kept across generated-frame requests (native).
const SHEET_CACHE_BYTES: usize = 128 * 1024 * 1024;

/// The package plus a shared decoded-sheet cache: every generated frame of
/// a cached sheet is a crop instead of another PNG decode.
struct CachedSheets {
    package: SharedPackage,
    cache: Mutex<SheetCache>,
}

impl PackageRead for CachedSheets {
    fn read(&self, reference: AssetReference<'_>) -> Result<Vec<u8>, AssetError> {
        self.package.read(reference)
    }

    fn decoded_sheet(&self, reference: AssetReference<'_>) -> Option<Arc<DecodedSheet>> {
        let relative = relative_path(reference).ok()?;
        if let Some(sheet) = self.cache.lock().unwrap_or_else(|p| p.into_inner()).get(&relative) {
            return Some(sheet);
        }
        let bytes = self.package.read(reference).ok()?;
        let admitted = declared_rgba_bytes(&bytes).is_some_and(|size| {
            self.cache
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .admits(size)
        });
        if !admitted {
            return None;
        }
        let sheet = Arc::new(DecodedSheet::decode(&bytes).ok()?);
        self.cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(relative, Arc::clone(&sheet));
        Some(sheet)
    }
}

struct PackageAssetReader(Arc<CachedSheets>);

impl PackageAssetReader {
    fn uri(path: &Path) -> Result<String, AssetReaderError> {
        let path = path.to_str().ok_or_else(|| {
            AssetReaderError::Io(io::Error::other("non-UTF-8 package path").into())
        })?;
        Ok(format!("xlqy://{}", path.replace('\\', "/")))
    }

    fn map_error(path: &Path, error: RequestError) -> AssetReaderError {
        match error {
            RequestError::NotFound => AssetReaderError::NotFound(path.to_path_buf()),
            RequestError::Invalid(reason) => AssetReaderError::Io(io::Error::other(reason).into()),
        }
    }
}

impl AssetReader for PackageAssetReader {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<VecReader, AssetReaderError> {
        let uri = Self::uri(path)?;
        let bytes = PackageRequest::parse(&uri)
            .and_then(|request| request.render_image(self.0.as_ref()))
            .and_then(|bytes| match bytes.starts_with(b"RIFF") {
                // An enlarged picture; as in the browser Bevy gets its pixels.
                true => DecodedSheet::decode(&bytes)
                    .map(DecodedSheet::into_raw_frame)
                    .map_err(RequestError::Invalid),
                false => Ok(bytes),
            })
            .map_err(|error| Self::map_error(path, error))?;
        Ok(VecReader::new(bytes))
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<VecReader, AssetReaderError> {
        Err(AssetReaderError::NotFound(path.to_path_buf()))
    }

    async fn read_directory<'a>(
        &'a self,
        path: &'a Path,
    ) -> Result<Box<PathStream>, AssetReaderError> {
        Err(AssetReaderError::NotFound(path.to_path_buf()))
    }

    async fn is_directory<'a>(&'a self, _path: &'a Path) -> Result<bool, AssetReaderError> {
        Ok(false)
    }
}

/// Call before installing Bevy's `AssetPlugin` (`DefaultPlugins` includes it).
pub fn register_bevy_source(app: &mut App, package: SharedPackage) {
    let package = Arc::new(CachedSheets {
        package,
        cache: Mutex::new(SheetCache::new(SHEET_CACHE_BYTES)),
    });
    app.register_asset_source(
        "xlqy",
        AssetSourceBuilder::new(move || Box::new(PackageAssetReader(Arc::clone(&package)))),
    );
    app.add_plugins(crate::runtime_config::frame_image_loader::FrameImagePlugin);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn reader_rejects_non_package_routes_before_file_access() {
        // Arrange
        let route = PathBuf::from("player/variant?f=0");

        // Act
        let uri = PackageAssetReader::uri(&route).unwrap();

        // Assert
        assert_eq!(uri, "xlqy://player/variant?f=0");
        assert!(PackageRequest::parse(&uri).is_err());
    }
}
