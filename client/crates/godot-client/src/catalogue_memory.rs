//! The item catalogue this phone names when it logs in.
//!
//! The server skips its catalogue (about 0.5 MB on the wire) for a client
//! that names the same one. The one in the APK stays as old as the APK: a
//! logic update does not bring another, and most phones only take logic
//! updates. So the catalogue the server sends is kept in the app's files,
//! one per language and per server (online, 单机版), in the record the web
//! client uses (`xlqy_wire::catalogue_asset`).
//!
//! Every failure here only costs one more download. A record that is
//! damaged, too large or older than the APK's catalogue is deleted, and the
//! APK's own is named instead; one that is not the server's is answered with
//! the right catalogue, as for any other client.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use xlqy_core::i18n::Locale;
use xlqy_wire::catalogue_asset as asset;

/// The largest record written or read. The catalogue of 2026-12 has 2.2 MB.
const MAX_RECORD: u64 = 8 * 1024 * 1024;

/// The file name of `locale`'s record in the app's files.
pub fn file_name(locale: Locale) -> &'static str {
    match locale {
        Locale::ZhCn => "catalogue-zh-cn.bin",
        Locale::En => "catalogue-en.bin",
    }
}

/// The name of `locale`'s catalogue inside the APK (`catalogue/`).
pub fn built_in_name(locale: Locale) -> &'static str {
    match locale {
        Locale::ZhCn => "zh-cn.fbs",
        Locale::En => "en.fbs",
    }
}

/// The language of a catalogue frame. It carries display names for every
/// language but Chinese, whose names are the keys themselves.
fn locale_of(frame: &[u8]) -> Option<Locale> {
    xlqy_wire::i18n_link::display_names_of_frame(frame).map(|names| {
        if names.is_empty() {
            Locale::ZhCn
        } else {
            Locale::En
        }
    })
}

/// The catalogue the client has decoded and shows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Installed {
    locale: Locale,
    hash: u64,
    /// The record it was read from or is kept in; `None` for the APK's own.
    record: Option<PathBuf>,
}

/// A panic elsewhere must not cost this device its logins.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
pub struct CatalogueMemory {
    installed: Mutex<Option<Installed>>,
    /// The hash each record is to hold: a slower, older write gives way.
    wanted: Mutex<HashMap<PathBuf, u64>>,
    /// One reader or writer of the files at a time (never the main thread).
    files: Mutex<()>,
}

impl CatalogueMemory {
    /// The hash of the installed catalogue if it is `locale`'s, else 0 (the
    /// server then sends its own).
    pub fn hash(&self, locale: Locale) -> u64 {
        let installed = lock(&self.installed);
        installed
            .as_ref()
            .filter(|current| current.locale == locale)
            .map_or(0, |current| current.hash)
    }

    fn note(&self, locale: Locale, hash: u64, record: Option<PathBuf>) {
        *lock(&self.installed) = Some(Installed {
            locale,
            hash,
            record,
        });
    }

    /// Install the APK's catalogue at the start of the app.
    pub fn install_built_in(
        &self,
        locale: Locale,
        built_in: &[u8],
        install: impl FnOnce(&[u8]),
    ) -> bool {
        let Ok((hash, frame)) = asset::decode_asset(built_in, locale) else {
            return false;
        };
        install(frame);
        self.note(locale, hash, None);
        true
    }

    /// Before a login in `locale`: install the catalogue the server most
    /// likely has and return its hash. That is the one it sent last
    /// (`record`), else the installed one, else the APK's.
    pub fn prepare(
        &self,
        locale: Locale,
        record: Option<&Path>,
        built_in: impl FnOnce() -> Option<Vec<u8>>,
        install: impl FnOnce(&[u8]),
    ) -> u64 {
        let _one = lock(&self.files);
        let hash = self.hash(locale);
        let current = lock(&self.installed).clone();
        if hash != 0 && current.is_some_and(|c| c.record.is_some() && c.record.as_deref() == record)
        {
            return hash;
        }
        let kept = record.and_then(|path| read_record(path).map(|bytes| (path, bytes)));
        if hash != 0 && kept.is_none() {
            return hash;
        }
        let built_in = built_in();
        let own = built_in
            .as_deref()
            .and_then(|bytes| asset::decode_asset(bytes, locale).ok());
        if let Some((path, bytes)) = &kept {
            let own_hash = own.map_or(0, |(hash, _)| hash);
            if let Some((hash, frame)) = asset::decode_in_band_record(bytes, locale, own_hash) {
                // Out of the way while it is installed: should that ever end
                // the app, the next start does without it.
                let trying = path.with_extension("trying");
                if std::fs::rename(path, &trying).is_ok() {
                    install(frame);
                    let _ = std::fs::rename(&trying, path);
                    self.note(locale, hash, Some(path.to_path_buf()));
                    return hash;
                }
            }
            let _ = std::fs::remove_file(path);
            crate::client_log::record("the kept item catalogue is not usable: deleted");
            crate::error_report::note(crate::error_report::Topic::Loading, "kept item catalogue not usable");
        }
        if hash != 0 {
            return hash;
        }
        if let Some((hash, frame)) = own {
            install(frame);
            self.note(locale, hash, None);
            return hash;
        }
        0
    }

    /// The server sent `frame`, a whole catalogue, and it is installed. The
    /// language and record to keep it under, for [`Self::keep`].
    pub fn received(
        &self,
        frame: &[u8],
        record: impl FnOnce(Locale) -> Option<PathBuf>,
    ) -> Option<(Locale, PathBuf)> {
        let locale = locale_of(frame)?;
        let hash = asset::content_hash(frame);
        let record = record(locale);
        self.note(locale, hash, record.clone());
        let path = record?;
        lock(&self.wanted).insert(path.clone(), hash);
        Some((locale, path))
    }

    /// Write `frame` to `path` for the next start (a thread of its own calls
    /// this). The APK's own catalogue needs no record.
    pub fn keep(
        &self,
        frame: &[u8],
        locale: Locale,
        path: &Path,
        built_in: impl FnOnce() -> Option<Vec<u8>>,
    ) -> std::io::Result<()> {
        let _one = lock(&self.files);
        let hash = asset::content_hash(frame);
        if lock(&self.wanted).get(path) != Some(&hash) {
            return Ok(());
        }
        let own = built_in()
            .and_then(|bytes| asset::decode_asset(&bytes, locale).ok().map(|(own, _)| own))
            .unwrap_or(0);
        let record = asset::encode_in_band_record(locale, own, frame);
        if own == hash || record.len() as u64 > MAX_RECORD {
            return match std::fs::remove_file(path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        write_whole(path, &record)
    }
}

/// The bytes of a record, or `None` when there is none. One that cannot be a
/// record by its size is deleted unread.
fn read_record(path: &Path) -> Option<Vec<u8>> {
    let length = std::fs::metadata(path).ok()?.len();
    if length > MAX_RECORD {
        let _ = std::fs::remove_file(path);
        return None;
    }
    std::fs::read(path).ok()
}

/// Write next to `path`, flush to the disk, then take its place: a killed
/// app leaves the old record or the new one, never half of one.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let part = path.with_extension("part");
    let written = std::fs::File::create(&part).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    written
        .and_then(|()| std::fs::rename(&part, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&part);
        })
}

#[cfg(test)]
#[path = "catalogue_memory_tests.rs"]
mod tests;
