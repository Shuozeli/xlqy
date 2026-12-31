//! One `xlqy://` package request: what it needs and how it is produced.

use std::fmt;

use super::frames::mount::{MountFrameError, MountFrameKey};
use super::frames::player::{PlayerFrameError, PlayerFrameKey};
use super::frames::{FrameError, SpriteFrameKey};
use super::{AssetError, AssetReference, PackageRead};

/// A parsed package URI. Generated frames are rendered from package sheets;
/// every other request is a single immutable package file.
#[derive(Debug, Eq, PartialEq)]
pub enum PackageRequest<'a> {
    Sprite(SpriteFrameKey),
    Player(PlayerFrameKey),
    Mount(MountFrameKey),
    File(AssetReference<'a>),
}

/// `NotFound` is a missing or undeclared identity; `Invalid` is malformed
/// input or a failure to decode/encode package bytes. Neither has a fallback.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RequestError {
    NotFound,
    Invalid(String),
}

impl fmt::Display for RequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => formatter.write_str("package asset not found"),
            Self::Invalid(reason) => formatter.write_str(reason),
        }
    }
}

impl std::error::Error for RequestError {}

impl From<AssetError> for RequestError {
    fn from(error: AssetError) -> Self {
        match error {
            AssetError::UnknownId | AssetError::MissingFile => Self::NotFound,
            other => Self::Invalid(other.to_string()),
        }
    }
}

impl From<FrameError> for RequestError {
    fn from(error: FrameError) -> Self {
        match error {
            FrameError::Asset(asset) => asset.into(),
            FrameError::InvalidKey => Self::NotFound,
            other => Self::Invalid(other.to_string()),
        }
    }
}

impl From<PlayerFrameError> for RequestError {
    fn from(error: PlayerFrameError) -> Self {
        match error {
            PlayerFrameError::Asset(asset) => asset.into(),
            PlayerFrameError::InvalidKey | PlayerFrameError::NoFrame => Self::NotFound,
            other => Self::Invalid(other.to_string()),
        }
    }
}

impl From<MountFrameError> for RequestError {
    fn from(error: MountFrameError) -> Self {
        match error {
            MountFrameError::Asset(asset) => asset.into(),
            MountFrameError::InvalidKey | MountFrameError::MissingDeclaration => Self::NotFound,
            other => Self::Invalid(other.to_string()),
        }
    }
}

impl<'a> PackageRequest<'a> {
    pub fn parse(uri: &'a str) -> Result<Self, RequestError> {
        if uri.starts_with("xlqy://generated/player/") {
            return Ok(Self::Player(PlayerFrameKey::parse(uri)?));
        }
        if uri.starts_with("xlqy://generated/mount/") {
            return Ok(Self::Mount(MountFrameKey::parse(uri)?));
        }
        if uri.starts_with("xlqy://generated/sprite/") {
            return Ok(Self::Sprite(SpriteFrameKey::parse(uri)?));
        }
        AssetReference::from_package_uri(uri)
            .map(Self::File)
            .map_err(|error| RequestError::Invalid(error.to_string()))
    }

    /// Every package file `render` reads, deduplicated, in first-use order.
    #[allow(dead_code)]
    pub fn required(&self) -> Result<Vec<AssetReference<'_>>, RequestError> {
        let mut references = match self {
            Self::Sprite(key) => vec![key.sheet_reference()],
            Self::Player(key) => key
                .required_sheets()?
                .into_iter()
                .map(AssetReference::Static)
                .collect(),
            Self::Mount(key) => key
                .required_sheets()?
                .into_iter()
                .map(AssetReference::Static)
                .collect(),
            Self::File(reference) => vec![*reference],
        };
        let mut seen = Vec::with_capacity(references.len());
        references.retain(|reference| {
            let duplicate = seen.contains(reference);
            if !duplicate {
                seen.push(*reference);
            }
            !duplicate
        });
        Ok(references)
    }

    /// The file and the frame in it when this request is a block picture
    /// (`blocks`): column and row.
    pub fn block_frame(&self) -> Option<(AssetReference<'_>, u32, u32)> {
        match self {
            Self::Sprite(key) => {
                let (column, row) = key.block_cell()?;
                Some((key.sheet_reference(), column, row))
            }
            Self::File(reference @ AssetReference::Static(path)) => {
                let blocks = path.rsplit_once('.')?.1 == super::blocks::EXTENSION;
                blocks.then_some((*reference, 0, 0))
            }
            _ => None,
        }
    }

    /// Bytes for the client image loader: block pictures as in-process blocks
    /// (`blocks`), generated frames as in-process RGBA
    /// frames (`frames::raw`), package files unchanged.
    pub fn render_image(&self, package: &dyn PackageRead) -> Result<Vec<u8>, RequestError> {
        if let Some((reference, column, row)) = self.block_frame() {
            return super::blocks::BlockDecoder::decode(&package.read(reference)?, column, row)
                .ok_or_else(|| RequestError::Invalid("damaged block picture".into()));
        }
        Ok(match self {
            Self::Sprite(key) => super::frames::raw::encode(key.render_rgba(package)?),
            Self::Player(key) => super::frames::raw::encode(key.render_rgba(package)?),
            Self::Mount(key) => super::frames::raw::encode(key.render_rgba(package)?),
            Self::File(reference) => package.read(*reference)?,
        })
    }

    /// Whether this request composes a frame from package sheets.
    #[allow(dead_code)]
    pub fn is_generated(&self) -> bool {
        !matches!(self, Self::File(_))
    }

    #[cfg(test)]
    pub fn render(&self, package: &dyn PackageRead) -> Result<Vec<u8>, RequestError> {
        Ok(match self {
            Self::Sprite(key) => key.render_png(package)?,
            Self::Player(key) => key.render_png(package)?,
            Self::Mount(key) => key.render_png(package)?,
            Self::File(reference) => package.read(*reference)?,
        })
    }
}
