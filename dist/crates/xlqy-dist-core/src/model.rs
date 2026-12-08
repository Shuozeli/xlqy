//! Typed runtime models. FlatBuffers are converted into these after
//! validation; unknown enum values and malformed fields fail closed.

use anyhow::{bail, Result};

use crate::Hash;
use crate::MIB;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Platform {
    Any,
    MacosArm64,
    WindowsX64,
    /// Android logic bundles (`android` channel only).
    AndroidArm64,
    AndroidX86_64,
}

impl Platform {
    pub fn parse(text: &str) -> Result<Self> {
        Ok(match text {
            "any" => Self::Any,
            "macos-arm64" => Self::MacosArm64,
            "windows-x64" => Self::WindowsX64,
            "android-arm64" => Self::AndroidArm64,
            "android-x86_64" => Self::AndroidX86_64,
            other => bail!(
                "unsupported platform {other:?} (macos-arm64 | windows-x64 | android-arm64 | android-x86_64 | any)"
            ),
        })
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::MacosArm64 => "macos-arm64",
            Self::WindowsX64 => "windows-x64",
            Self::AndroidArm64 => "android-arm64",
            Self::AndroidX86_64 => "android-x86_64",
        }
    }
    pub fn to_wire(self) -> u8 {
        match self {
            Self::Any => 0,
            Self::MacosArm64 => 1,
            Self::WindowsX64 => 2,
            Self::AndroidArm64 => 3,
            Self::AndroidX86_64 => 4,
        }
    }
    pub fn from_wire(value: u8) -> Result<Self> {
        Ok(match value {
            0 => Self::Any,
            1 => Self::MacosArm64,
            2 => Self::WindowsX64,
            3 => Self::AndroidArm64,
            4 => Self::AndroidX86_64,
            other => bail!("unknown platform value {other}"),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Product {
    Game,
    Launcher,
}

impl Product {
    pub fn parse(text: &str) -> Result<Self> {
        Ok(match text {
            "game" => Self::Game,
            "launcher" => Self::Launcher,
            other => bail!("unsupported product {other:?} (game | launcher)"),
        })
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Launcher => "launcher",
        }
    }
    pub fn to_wire(self) -> u8 {
        match self {
            Self::Game => 1,
            Self::Launcher => 2,
        }
    }
    pub fn from_wire(value: u8) -> Result<Self> {
        Ok(match value {
            1 => Self::Game,
            2 => Self::Launcher,
            other => bail!("unknown product value {other}"),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    Symlink,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlobRef {
    pub sha256: Hash,
    pub stored_length: u64,
    pub decoded_length: u64,
    pub decoded_sha256: Hash,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub blob_index: u32,
    pub offset: u64,
    pub length: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub kind: EntryKind,
    pub mode: u16,
    pub size: u64,
    pub sha256: Option<Hash>,
    pub segments: Vec<Segment>,
    pub link_target: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchSpec {
    pub executable: String,
    pub args: Vec<String>,
}

/// Packing parameters. Part of the determinism contract: changing any value
/// changes blob names, so they are recorded in every manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackParams {
    pub cdc_min: u32,
    pub cdc_avg: u32,
    pub cdc_max: u32,
    pub chunk_threshold: u64,
    pub blob_target_decoded: u64,
    pub blob_max_stored: u64,
    pub zstd_level_text: i32,
    pub zstd_level_media: i32,
}

impl Default for PackParams {
    fn default() -> Self {
        Self {
            cdc_min: 512 * 1024,
            cdc_avg: 2 * 1024 * 1024,
            cdc_max: 8 * 1024 * 1024,
            chunk_threshold: 8 * MIB,
            blob_target_decoded: 16 * MIB,
            blob_max_stored: 20 * MIB,
            zstd_level_text: 19,
            zstd_level_media: 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub product: Product,
    pub platform: Platform,
    pub version: String,
    pub build_seq: u64,
    pub source_commit: Option<String>,
    pub protocol_tag: Vec<u8>,
    pub save_schema_version: u32,
    pub min_launcher_build_seq: u64,
    pub launch: Option<LaunchSpec>,
    /// Sorted by `sha256`, unique.
    pub blobs: Vec<BlobRef>,
    /// Sorted by path bytes, unique.
    pub entries: Vec<Entry>,
    pub install_size: u64,
    pub created_unix: u64,
    pub pack_params: PackParams,
}

pub const MANIFEST_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelEntry {
    pub product: Product,
    pub platform: Platform,
    pub build_seq: u64,
    pub version: String,
    pub manifest_sha256: Hash,
    pub manifest_length: u64,
    pub mandatory_min_build_seq: u64,
    pub rollout_permille: u16,
    pub allow_downgrade: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelPointer {
    pub channel: String,
    pub seq: u64,
    pub issued_unix: u64,
    pub expires_unix: u64,
    /// Primary mirrors, in order.
    pub base_urls: Vec<String>,
    /// Sorted by (product, platform), unique.
    pub entries: Vec<ChannelEntry>,
    /// Backup mirrors (schema field appended for launcher build 5): used
    /// for a file only after it failed on the primaries. Older launchers
    /// ignore the field. Empty = not encoded at all, so a pointer without
    /// backups is byte-identical to one written before the field existed.
    pub backup_base_urls: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyRef {
    pub key_id: [u8; 8],
    pub public: [u8; 32],
    pub not_after_unix: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeySet {
    pub version: u64,
    pub release_keys: Vec<KeyRef>,
    pub threshold: u8,
}
