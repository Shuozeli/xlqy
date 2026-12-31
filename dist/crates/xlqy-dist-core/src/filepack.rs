//! One file with a part of a published site (`*.xlqy`, `docs/file-packs.md`),
//! for players who get a release from somebody else instead of the CDN.
//!
//! ```text
//! xlqy-pack 1 <length of the index, 10 digits>\n
//! kind=assets | program | update\n
//! platform=any | windows-x64 | macos-arm64\n
//! version=<text>\n
//! file <length> <name>\n            one line for each file, in the order of the data
//! <the files, one after the other>
//! ```
//!
//! The names are those of the site (`v1/keys.xsg`, `v1/blobs/..`). Nothing in
//! a pack is trusted because of where it is: the launcher verifies the signed
//! files with its root keys and takes a blob only when the signed manifest
//! asks for its SHA-256. The lines before the files are for words on the
//! screen. The size of the whole file follows from the index, so a download
//! that was cut off is noticed at once.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};

use crate::model::Platform;
use crate::store::blob_rel_path;
use crate::{hex_hash, Hash};

pub const EXTENSION: &str = "xlqy";
const MAGIC: &str = "xlqy-pack 1 ";
/// Magic, ten digits and a line break.
const HEAD_LENGTH: u64 = MAGIC.len() as u64 + 11;
const MAX_INDEX: u64 = 8 * 1024 * 1024;
/// A signed file; blobs are streamed.
const MAX_SMALL_FILE: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PackKind {
    /// Blobs with nothing but art, maps and sound.
    Assets,
    /// The signed files of a release and every blob that no asset pack has.
    Program,
    /// The signed files of a release and the blobs new since an older one.
    Update,
}

impl PackKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Assets => "assets",
            Self::Program => "program",
            Self::Update => "update",
        }
    }

    fn parse(text: &str) -> Result<Self> {
        Ok(match text {
            "assets" => Self::Assets,
            "program" => Self::Program,
            "update" => Self::Update,
            _ => bail!("unknown kind {text:?}"),
        })
    }

    /// Has the signed files of a release.
    pub fn has_release(self) -> bool {
        self != Self::Assets
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackInfo {
    pub kind: PackKind,
    pub platform: Platform,
    pub version: String,
}

/// Why a file cannot be read as a pack.
#[derive(Debug)]
pub enum PackError {
    Unreadable(std::io::Error),
    /// Something else, or a pack of a later format.
    Foreign,
    /// Fewer bytes than its index says.
    CutOff { found: u64, expected: u64 },
    Damaged(String),
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreadable(error) => write!(f, "cannot read: {error}"),
            Self::Foreign => write!(f, "not a pack of this format"),
            Self::CutOff { found, expected } => write!(f, "cut off: {found} of {expected} bytes"),
            Self::Damaged(why) => write!(f, "damaged: {why}"),
        }
    }
}

impl std::error::Error for PackError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub offset: u64,
    pub length: u64,
}

/// An opened pack: only its index was read.
#[derive(Clone, Debug)]
pub struct FilePack {
    pub path: PathBuf,
    pub info: PackInfo,
    files: BTreeMap<String, Span>,
}

/// `v1/...` in the plain letters that a site uses.
pub fn plain_name(name: &str) -> bool {
    name.starts_with("v1/")
        && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"/.-_".contains(&b))
}

fn parse_index(text: &str, data: u64) -> Result<(PackInfo, BTreeMap<String, Span>, u64)> {
    let mut lines = text.strip_suffix('\n').context("no last line break")?.split('\n');
    let mut field = |name: &str| {
        lines
            .next()
            .and_then(|line| line.strip_prefix(name)?.strip_prefix('='))
            .with_context(|| format!("no {name}"))
    };
    let info = PackInfo {
        kind: PackKind::parse(field("kind")?)?,
        platform: Platform::parse(field("platform")?)?,
        version: field("version")?.to_owned(),
    };
    let mut files = BTreeMap::new();
    let mut offset = data;
    for line in lines {
        let rest = line.strip_prefix("file ").context("unknown line")?;
        let (length, name) = rest.split_once(' ').context("short file line")?;
        let length: u64 = length.parse()?;
        ensure!(plain_name(name), "bad name {name:?}");
        ensure!(files.insert(name.to_owned(), Span { offset, length }).is_none(), "{name} twice");
        offset = offset.checked_add(length).context("too long")?;
    }
    ensure!(!files.is_empty(), "no files");
    Ok((info, files, offset))
}

impl FilePack {
    pub fn open(path: &Path) -> std::result::Result<Self, PackError> {
        let mut file = fs::File::open(path).map_err(PackError::Unreadable)?;
        let found = file.metadata().map_err(PackError::Unreadable)?.len();
        let mut head = vec![0; HEAD_LENGTH.min(found) as usize];
        file.read_exact(&mut head).map_err(PackError::Unreadable)?;
        let digits = head
            .strip_prefix(MAGIC.as_bytes())
            .and_then(|rest| rest.strip_suffix(b"\n"))
            .and_then(|digits| std::str::from_utf8(digits).ok());
        let Some(length) = digits.and_then(|digits| digits.parse::<u64>().ok()).filter(|&n| n <= MAX_INDEX) else {
            return Err(PackError::Foreign);
        };
        let data = HEAD_LENGTH + length;
        if found < data {
            return Err(PackError::CutOff { found, expected: data });
        }
        let mut index = vec![0; length as usize];
        file.read_exact(&mut index).map_err(PackError::Unreadable)?;
        let text = String::from_utf8(index).map_err(|_| PackError::Damaged("index".into()))?;
        let (info, files, expected) = parse_index(&text, data).map_err(|e| PackError::Damaged(format!("index: {e:#}")))?;
        if found < expected {
            return Err(PackError::CutOff { found, expected });
        }
        if found > expected {
            return Err(PackError::Damaged(format!("{} bytes too many", found - expected)));
        }
        Ok(Self { path: path.to_path_buf(), info, files })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    pub fn file(&self, name: &str) -> Option<Span> {
        self.files.get(name).copied()
    }

    pub fn blob(&self, sha: &Hash) -> Option<Span> {
        self.file(&blob_rel_path(sha))
    }

    /// The bytes of one file, unverified.
    pub fn reader(&self, span: Span) -> std::io::Result<impl Read> {
        let mut file = fs::File::open(&self.path)?;
        file.seek(SeekFrom::Start(span.offset))?;
        Ok(file.take(span.length))
    }

    /// A signed file, whole.
    pub fn read_small(&self, name: &str) -> Result<Vec<u8>> {
        let span = self.file(name).with_context(|| format!("no {name}"))?;
        ensure!(span.length <= MAX_SMALL_FILE, "{name} is too large");
        let mut bytes = Vec::with_capacity(span.length as usize);
        self.reader(span)?.read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 == span.length, "{name} is cut off");
        Ok(bytes)
    }
}

/// Where the bytes of a file in a new pack come from.
pub enum Source {
    Bytes(Vec<u8>),
    /// A blob of the site; its bytes are checked while they are copied.
    Blob { path: PathBuf, length: u64, sha256: Hash },
}

impl Source {
    fn length(&self) -> u64 {
        match self {
            Self::Bytes(bytes) => bytes.len() as u64,
            Self::Blob { length, .. } => *length,
        }
    }
}

/// Write a new pack (never over an old one) and return it opened.
pub fn write_pack(out: &Path, info: &PackInfo, files: &[(String, Source)]) -> Result<FilePack> {
    ensure!(!out.exists(), "{} already exists", out.display());
    ensure!(!info.version.contains(['\n', '\r']), "bad version");
    let mut index = format!("kind={}\nplatform={}\nversion={}\n", info.kind.as_str(), info.platform.as_str(), info.version);
    for (name, source) in files {
        index += &format!("file {} {name}\n", source.length());
    }
    let partial = out.with_extension("partial");
    let result = write_all(&partial, &index, files);
    if let Err(error) = result {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    fs::rename(&partial, out).with_context(|| format!("move to {}", out.display()))?;
    Ok(FilePack::open(out)?)
}

fn write_all(partial: &Path, index: &str, files: &[(String, Source)]) -> Result<()> {
    use sha2::{Digest, Sha256};
    let mut out = fs::File::create(partial).with_context(|| format!("create {}", partial.display()))?;
    out.write_all(format!("{MAGIC}{:010}\n{index}", index.len()).as_bytes())?;
    let mut buffer = vec![0; 1 << 20];
    for (name, source) in files {
        match source {
            Source::Bytes(bytes) => out.write_all(bytes)?,
            Source::Blob { path, length, sha256 } => {
                let mut blob = fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
                let (mut hasher, mut copied) = (Sha256::new(), 0);
                loop {
                    let n = blob.read(&mut buffer)?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&buffer[..n]);
                    out.write_all(&buffer[..n])?;
                    copied += n as u64;
                }
                let digest: Hash = hasher.finalize().into();
                ensure!(
                    digest == *sha256 && copied == *length,
                    "{name}: not the blob {}",
                    hex_hash(sha256)
                );
            }
        }
    }
    out.sync_all()?;
    Ok(())
}
