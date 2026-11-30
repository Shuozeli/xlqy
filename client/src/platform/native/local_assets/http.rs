//! Package files read from a static asset origin (`{base}/assets/{path}`)
//! when the native process has no local package root. The game server is
//! never asked for an image.

use std::io::Read;

use url::Url;

use super::{AssetError, AssetReference, MAX_ASSET_BYTES};
use crate::package_assets::{relative_path, PackageRead};

pub struct HttpPackage {
    base: Url,
}

impl HttpPackage {
    pub fn new(base: &str) -> Result<Self, AssetError> {
        let base = Url::parse(base).map_err(|_| AssetError::InvalidRoot)?;
        if !matches!(base.scheme(), "http" | "https") || base.cannot_be_a_base() {
            return Err(AssetError::InvalidRoot);
        }
        Ok(Self { base })
    }

    pub fn file_url(&self, relative: &str) -> Result<Url, AssetError> {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .map_err(|_| AssetError::InvalidRoot)?
            .pop_if_empty()
            .push("assets")
            .extend(relative.split('/'));
        Ok(url)
    }

    pub fn read_relative(&self, relative: &str) -> Result<Vec<u8>, AssetError> {
        let url = self.file_url(relative)?;
        let response = match ureq::get(url.as_str()).call() {
            Ok(response) => response,
            Err(ureq::Error::StatusCode(404)) => return Err(AssetError::MissingFile),
            Err(_) => return Err(AssetError::ReadFailed),
        };
        let mut bytes = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(MAX_ASSET_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| AssetError::ReadFailed)?;
        if bytes.len() > MAX_ASSET_BYTES {
            return Err(AssetError::TooLarge);
        }
        Ok(bytes)
    }
}

impl PackageRead for HttpPackage {
    fn read(&self, reference: AssetReference<'_>) -> Result<Vec<u8>, AssetError> {
        self.read_relative(&relative_path(reference)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_url_percent_encodes_source_paths_under_the_assets_mount() {
        // Arrange
        let package = HttpPackage::new("http://cdn.example.test/beta/").unwrap();

        // Act
        let url = package.file_url("tiles/杭州城/0001.png").unwrap();

        // Assert
        assert_eq!(
            url.as_str(),
            "http://cdn.example.test/beta/assets/tiles/%E6%9D%AD%E5%B7%9E%E5%9F%8E/0001.png"
        );
    }

    #[test]
    fn non_http_origin_is_rejected() {
        // Arrange
        let base = "file:///tmp/assets";

        // Act
        let package = HttpPackage::new(base);

        // Assert
        assert!(matches!(package, Err(AssetError::InvalidRoot)));
    }
}
