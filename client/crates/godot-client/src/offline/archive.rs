//! The game data for offline play: which archive, and unpacking it.

use std::path::{Path, PathBuf};

use super::set;
use crate::apk_pack::NativeAssetStore;

pub(super) const APK_ARCHIVE: &str = "xlqy-offline-data.tgz";
const APK_HASH: &str = "xlqy-offline-data.hash";
const UPDATE_ARCHIVE: &str = "offline-data.tgz";
const UPDATE_HASH: &str = "offline-data.hash";

/// One archive the server data can come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArchiveSource {
    /// A stored asset inside the APK.
    Apk(String),
    /// A file of an installed logic update.
    File(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub source: ArchiveSource,
    pub hash: String,
}

/// Pick the archive matching `expected` (the running logic version's own
/// archive first, then the APK's). Without an expected hash (development
/// builds) the first archive found is used.
pub fn choose_archive(
    candidates: &[Candidate],
    expected: Option<&str>,
) -> Result<Candidate, String> {
    let Some(expected) = expected else {
        return candidates
            .first()
            .cloned()
            .ok_or_else(|| "安装包里没有单机版数据".to_owned());
    };
    if let Some(found) = candidates.iter().find(|c| c.hash == expected) {
        return Ok(found.clone());
    }
    let have = candidates
        .iter()
        .map(|c| c.hash.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    Err(format!(
        "单机版数据与当前游戏程序的版本不一致（需要 {expected}，现有 {}），请安装最新的完整版安装包。",
        if have.is_empty() { "无" } else { have.as_str() }
    ))
}

pub(super) fn read_hash(text: Option<String>) -> Option<String> {
    let hash = text?.trim().to_owned();
    (!hash.is_empty() && hash.chars().all(|c| c.is_ascii_hexdigit())).then_some(hash)
}

pub(super) fn candidates(
    files_dir: &Path,
    store: &NativeAssetStore,
    running_seq: u64,
) -> Vec<Candidate> {
    let mut out = Vec::new();
    if running_seq > 0 {
        let dir = files_dir
            .join("logic")
            .join("versions")
            .join(running_seq.to_string());
        if let Some(hash) = read_hash(std::fs::read_to_string(dir.join(UPDATE_HASH)).ok()) {
            if dir.join(UPDATE_ARCHIVE).is_file() {
                out.push(Candidate {
                    source: ArchiveSource::File(dir.join(UPDATE_ARCHIVE)),
                    hash,
                });
            }
        }
    }
    if let Some(hash) = read_hash(store.read_apk_meta_file(APK_HASH)) {
        out.push(Candidate {
            source: ArchiveSource::Apk(APK_ARCHIVE.to_owned()),
            hash,
        });
    }
    out
}

/// Counts the compressed bytes read, for the progress bar.
#[cfg_attr(not(feature = "offline_server"), allow(dead_code))]
pub(super) struct Progress<R> {
    pub(super) inner: R,
    pub(super) read: u64,
    pub(super) total: u64,
    pub(super) generation: u64,
    pub(super) last_percent: u8,
}

impl<R: std::io::Read> std::io::Read for Progress<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        let percent = ((self.read * 100) / self.total.max(1)).min(99) as u8;
        if percent != self.last_percent {
            self.last_percent = percent;
            if !set(self.generation, |state| state.percent = percent) {
                return Err(std::io::Error::other("cancelled"));
            }
        }
        Ok(n)
    }
}

fn open_archive(
    source: &ArchiveSource,
    store: &NativeAssetStore,
) -> Result<(Box<dyn std::io::Read>, u64), String> {
    match source {
        ArchiveSource::Apk(name) => store
            .apk_asset_reader(name)
            .map(|(reader, size)| (Box::new(reader) as Box<dyn std::io::Read>, size))
            .ok_or_else(|| format!("安装包里缺少 {name}（需以不压缩方式打包）")),
        ArchiveSource::File(path) => {
            let file = std::fs::File::open(path).map_err(|e| format!("无法读取单机数据：{e}"))?;
            let size = file.metadata().map(|m| m.len()).unwrap_or(0);
            Ok((Box::new(std::io::BufReader::new(file)), size))
        }
    }
}

#[cfg(feature = "offline_server")]
pub(super) fn extract(
    generation: u64,
    source: &ArchiveSource,
    store: &NativeAssetStore,
    data: &Path,
) -> Result<(), String> {
    let (reader, size) = open_archive(source, store)?;
    let partial = data.with_extension("partial");
    let _ = std::fs::remove_dir_all(&partial);
    let _ = std::fs::remove_dir_all(data);
    std::fs::create_dir_all(&partial).map_err(|e| format!("无法创建单机数据目录：{e}"))?;
    let progress = Progress {
        inner: reader,
        read: 0,
        total: size,
        generation,
        last_percent: 0,
    };
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(std::io::BufReader::new(
        progress,
    )));
    archive.set_preserve_permissions(false);
    archive.set_preserve_mtime(false);
    archive
        .unpack(&partial)
        .map_err(|e| format!("解压单机数据失败：{e}"))?;
    std::fs::write(partial.join(super::COMPLETE_MARKER), b"ok")
        .map_err(|e| format!("无法写入单机数据：{e}"))?;
    std::fs::rename(&partial, data).map_err(|e| format!("无法保存单机数据：{e}"))?;
    Ok(())
}

#[cfg(not(feature = "offline_server"))]
pub(super) fn extract(
    _: u64,
    source: &ArchiveSource,
    store: &NativeAssetStore,
    _: &Path,
) -> Result<(), String> {
    open_archive(source, store).map(|_| ())
}

/// Remove data folders of other versions (and unfinished unpacks).
pub(super) fn remove_other_data(root: &Path, keep: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path != keep && name.to_string_lossy().starts_with("data-") {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}
