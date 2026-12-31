//! Installing from files (从文件安装, `docs/file-packs.md`): asset, program and
//! update packs ([`xlqy_dist_core::filepack`]) that a player got from
//! somebody else.
//!
//! A pack only replaces the way of the bytes. The release comes out of a
//! program or update pack by the same checks as from the network (root keys,
//! release keys, manifest digest), or from the network when only an asset
//! pack was chosen. [`fill_cache`] copies the blobs that the install asks for
//! into the download cache and hashes them on the way; the install itself is
//! the usual one. What no pack has is downloaded, after the player was told
//! how much it is ([`Prepared::missing_bytes`]).

use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use xlqy_dist_core::filepack::{FilePack, PackError, Span, EXTENSION};
use xlqy_dist_core::model::{BlobRef, Platform};
use xlqy_dist_core::trust::TrustState;
use xlqy_dist_core::{hex_hash, Hash};

use crate::download::{cached_path, DownloadStats};
use crate::error::{fail, kind_of, Classify, Kind};
use crate::fsutil::rename_retry;
use crate::install::{install, needed_blobs, InstallReport};
use crate::offline::local_name;
use crate::ops::{self, Config};
use crate::progress::{Phase, Progress};
use crate::recovery::load_trust;
use crate::remote::Release;
use crate::repair::RepairReport;
use crate::state::Installed;
use crate::transport::Transport;

/// Readers at once: more do not help on a single file.
const READERS: usize = 2;

fn shown(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

fn refused(message: String) -> anyhow::Error {
    fail(Kind::PackFile, message)
}

pub fn megabytes(bytes: u64) -> String {
    format!("{:.0}", (bytes as f64 / 1_000_000.0).ceil())
}

/// Recognise `path` by its content. The errors are sentences for the player.
pub fn open_pack(path: &Path) -> Result<FilePack> {
    let name = shown(path);
    let pack = FilePack::open(path).map_err(|error| {
        crate::logfile::write(&format!("pack {}: {error}", path.display()));
        refused(match error {
            PackError::Unreadable(_) => format!("无法读取「{name}」。请确认文件还在原来的位置，而且没有被别的程序占用。"),
            PackError::Foreign => format!("「{name}」不是仙侣奇缘3 的素材包、程序或更新文件。请选名字以 .xlqy 结尾的文件。"),
            PackError::CutOff { found, expected } => format!(
                "「{name}」没有下载完整：应有 {} MB，现在只有 {} MB。请重新下载这个文件。",
                megabytes(expected),
                megabytes(found)
            ),
            PackError::Damaged(_) => damaged(&name),
        })
    })?;
    if for_another_system(&pack) {
        let (theirs, ours) = if cfg!(windows) { ("Mac", "Windows") } else { ("Windows", "Mac") };
        return Err(refused(format!("「{name}」是给 {theirs} 用的。这台电脑请选名字里带 {ours} 的文件。")));
    }
    Ok(pack)
}

fn for_another_system(pack: &FilePack) -> bool {
    !matches!(pack.info.platform, Platform::Any) && pack.info.platform != crate::current_platform()
}

fn damaged(name: &str) -> String {
    format!("「{name}」已经损坏，没有使用它。请重新下载这个文件。")
}

/// Pack files in the folder of a Setup (on macOS: beside its bundle). Nobody
/// chose these: one for the other system is no mistake, it is left alone.
pub fn beside(exe: &Path) -> Vec<PathBuf> {
    let bundle = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"));
    let Some(files) = bundle.unwrap_or(exe).parent().and_then(|dir| fs::read_dir(dir).ok()) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = files
        .flatten()
        .map(|file| file.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION)))
        .filter(|path| !FilePack::open(path).is_ok_and(|pack| for_another_system(&pack)))
        .collect();
    found.sort();
    found
}

/// The signed files of a pack as answers to [`crate::offline::PAYLOAD_BASE`] requests.
struct PackTransport<'a>(&'a FilePack);

impl Transport for PackTransport<'_> {
    fn fetch(&self, url: &str, limit: u64, sink: &mut dyn FnMut(&[u8]) -> Result<()>) -> Result<u64> {
        let name = local_name(url)?;
        let bytes = self.0.read_small(name).kind(Kind::Integrity)?;
        if bytes.len() as u64 > limit {
            return Err(fail(Kind::Integrity, format!("{url}: larger than {limit} bytes")));
        }
        sink(&bytes)?;
        Ok(bytes.len() as u64)
    }
}

/// The release in `pack` and the trust to keep with it. A pack may be older
/// than what the network showed before: that is no attack, the player chose
/// the file, but what was seen is not forgotten for it.
fn pack_release(cfg: &Config, pack: &FilePack, trust: &TrustState) -> Result<(Release, TrustState)> {
    let channel = match pack.file(&format!("v1/channels/{}.xsg", cfg.channel)) {
        Some(_) => cfg.channel.clone(),
        None => "stable".to_owned(),
    };
    let mut trial = trust.clone();
    let known = trial.channels.remove(&channel);
    let transport = PackTransport(pack);
    let result = ops::local_release(cfg, &transport, &channel, &mut trial).and_then(|release| {
        let seen = trial.channels.get(&channel).copied();
        match (known, seen) {
            (Some(known), Some(seen)) if seen.0 == known.0 && seen.1 != known.1 => {
                return Err(fail(Kind::Signature, format!("channel {channel}: another pointer with seq {}", seen.0)))
            }
            (Some(known), Some(seen)) if seen.0 < known.0 => {
                trial.channels.insert(channel.clone(), known);
            }
            _ => ops::remember_mirrors(&cfg.layout(), &release.pointer),
        }
        Ok(release)
    });
    let release = result.map_err(|error| {
        crate::logfile::write(&format!("pack {}: {error:#}", pack.path.display()));
        let name = shown(&pack.path);
        refused(match kind_of(&error) {
            Kind::Signature | Kind::RootMismatch => {
                format!("「{name}」没有我们的签名，或者被改过，没有使用它。请从玩家群的群文件重新下载。")
            }
            _ => damaged(&name),
        })
    })?;
    Ok((release, trial))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Install,
    /// This build is installed: its files are checked, broken ones replaced.
    Check,
    /// The installed build is newer than the chosen files.
    Nothing,
}

/// What an install from the chosen packs would do.
#[derive(Clone, Debug)]
pub struct Prepared {
    pub release: Release,
    pub step: Step,
    pub installed: Option<Installed>,
    /// Blobs to take out of the packs.
    pub pack_bytes: u64,
    /// Neither installed, downloaded before nor in a pack.
    pub missing_bytes: u64,
    trust: TrustState,
}

/// Verify the release and see what is missing; nothing is installed.
pub fn prepare(cfg: &Config, packs: &[FilePack], transport: &dyn Transport, progress: &Progress) -> Result<Prepared> {
    progress.set_phase(Phase::Checking);
    let layout = cfg.layout();
    let known = load_trust(&layout)?;
    let mut newest: Option<(Release, TrustState)> = None;
    for pack in packs.iter().filter(|pack| pack.info.kind.has_release()) {
        let found = pack_release(cfg, pack, &known)?;
        if newest.as_ref().is_none_or(|(best, _)| found.0.manifest.build_seq > best.manifest.build_seq) {
            newest = Some(found);
        }
    }
    let (release, trust) = match newest {
        Some(found) => found,
        None => {
            let mut trust = known;
            let health = ops::operation_health(cfg, &layout);
            let release = ops::fetch_verified(cfg, &layout, transport, progress, &mut trust, &health).map_err(|error| {
                if kind_of(&error) != Kind::Network {
                    return error;
                }
                crate::logfile::write(&format!("packs without a release: {error:#}"));
                refused("素材包已经选好，但是现在连不上下载服务器。请再点「从文件安装」，把「程序」文件也选上。".into())
            })?;
            (release, trust)
        }
    };
    let m = &release.manifest;
    if m.min_launcher_build_seq > cfg.launcher_build_seq {
        return Err(fail(Kind::LauncherTooOld, format!("build {} needs launcher build {}", m.build_seq, m.min_launcher_build_seq)));
    }
    let installed = ops::status(&layout)?.current;
    let step = match &installed {
        Some(i) if i.manifest_sha256 == release.manifest_sha256 => Step::Check,
        Some(i) if i.build_seq > m.build_seq => Step::Nothing,
        _ => Step::Install,
    };
    let (mut pack_bytes, mut missing_bytes) = (0, 0);
    if step == Step::Install {
        for blob in needed_blobs(&layout, m)? {
            let cached = cached_path(&layout.blob_cache(), &blob.sha256);
            if fs::metadata(cached).is_ok_and(|md| md.len() == blob.stored_length) {
                continue;
            }
            let sum = if packs.iter().any(|pack| pack.blob(&blob.sha256).is_some()) { &mut pack_bytes } else { &mut missing_bytes };
            *sum += blob.stored_length;
        }
    }
    layout.log(&format!(
        "packs: build {} ({}), {step:?}, {pack_bytes} bytes from files, {missing_bytes} bytes missing",
        m.build_seq, m.version
    ));
    progress.set_phase(Phase::Idle);
    Ok(Prepared { release, step, installed, pack_bytes, missing_bytes, trust })
}

fn with_packs(cfg: &Config, packs: &[FilePack]) -> Config {
    let mut cfg = cfg.clone();
    cfg.download.packs = packs.to_vec();
    cfg
}

/// Install what [`prepare`] found; missing blobs are downloaded.
pub fn install_prepared(
    cfg: &Config,
    packs: &[FilePack],
    prepared: &Prepared,
    transport: &dyn Transport,
    progress: &Progress,
) -> Result<InstallReport> {
    let layout = cfg.layout();
    let mut opts = with_packs(cfg, packs).install_options();
    opts.download.health = Some(ops::operation_health(cfg, &layout));
    install(&layout, transport, &prepared.release, &prepared.trust, &opts, progress)
}

/// [`Step::Check`]: verify the installed build, repairing it from the packs
/// and, for what they lack, from the network.
pub fn check_installed(cfg: &Config, packs: &[FilePack], transport: &dyn Transport, progress: &Progress) -> Result<RepairReport> {
    ops::verify(&with_packs(cfg, packs), Some(transport), progress)
}

enum Copied {
    Yes,
    Wrong,
}

fn copy_blob(pack: &FilePack, span: Span, blob: &BlobRef, cache: &Path, progress: &Progress) -> Result<Copied> {
    let unreadable = || refused(format!("无法读取「{}」。请确认文件还在原来的位置，而且没有被别的程序占用。", shown(&pack.path)));
    if span.length != blob.stored_length {
        return Ok(Copied::Wrong);
    }
    let mut reader = pack.reader(span).map_err(|_| unreadable())?;
    // Never `.part`: a download would go on where this copy stopped.
    let partial = cache.join(format!("{}.seed", hex_hash(&blob.sha256)));
    let mut out = fs::File::create(&partial).with_context(|| format!("create {}", partial.display()))?;
    let (mut hasher, mut buffer, mut copied) = (Sha256::new(), vec![0; 1 << 20], 0);
    loop {
        if progress.cancelled() {
            return Err(fail(Kind::Cancelled, "copy from a file cancelled"));
        }
        let n = reader.read(&mut buffer).map_err(|_| unreadable())?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        out.write_all(&buffer[..n]).with_context(|| format!("write {}", partial.display()))?;
        progress.add_bytes(n as u64);
        copied += n as u64;
    }
    drop(out);
    let digest: Hash = hasher.finalize().into();
    if digest != blob.sha256 {
        progress.done_bytes.fetch_sub(copied, Ordering::Relaxed);
        return Ok(Copied::Wrong);
    }
    rename_retry(&partial, &cached_path(cache, &blob.sha256)).with_context(|| format!("keep {}", partial.display()))?;
    Ok(Copied::Yes)
}

fn remove_copies(cache: &Path) {
    for entry in fs::read_dir(cache).into_iter().flatten().flatten() {
        if entry.path().extension().is_some_and(|e| e == "seed") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Copy what `missing` asks for out of the packs; returns what they lack.
/// Good blobs stay in the cache even when others turn out damaged.
pub(crate) fn fill_cache(
    cache: &Path,
    packs: &[FilePack],
    missing: VecDeque<BlobRef>,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
    stats: &mut DownloadStats,
) -> Result<VecDeque<BlobRef>> {
    remove_copies(cache);
    let left = Mutex::new(VecDeque::new());
    let queue = Mutex::new(missing);
    let failure: Mutex<Option<anyhow::Error>> = Mutex::new(None);
    let wrong: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let (taken, bytes) = (AtomicUsize::new(0), AtomicU64::new(0));
    let work = || loop {
        if failure.lock().unwrap().is_some() {
            return;
        }
        let Some(blob) = queue.lock().unwrap().pop_front() else {
            return;
        };
        let (mut good, mut bad) = (false, None);
        for (pack, span) in packs.iter().filter_map(|pack| Some((pack, pack.blob(&blob.sha256)?))) {
            match copy_blob(pack, span, &blob, cache, progress) {
                Ok(Copied::Yes) => {
                    taken.fetch_add(1, Ordering::Relaxed);
                    bytes.fetch_add(blob.stored_length, Ordering::Relaxed);
                    progress.blobs_done.fetch_add(1, Ordering::Relaxed);
                    good = true;
                    break;
                }
                Ok(Copied::Wrong) => {
                    log(&format!("pack {}: blob {} is damaged", pack.path.display(), hex_hash(&blob.sha256)));
                    bad.get_or_insert_with(|| shown(&pack.path));
                }
                Err(error) => {
                    failure.lock().unwrap().get_or_insert(error);
                    return;
                }
            }
        }
        if !good {
            wrong.lock().unwrap().extend(bad);
            left.lock().unwrap().push_back(blob);
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..READERS {
            scope.spawn(work);
        }
    });
    remove_copies(cache);
    log(&format!("packs: {} blobs, {} bytes", taken.load(Ordering::Relaxed), bytes.load(Ordering::Relaxed)));
    if let Some(error) = failure.into_inner().unwrap() {
        return Err(error);
    }
    if let Some(name) = wrong.into_inner().unwrap().first() {
        return Err(refused(format!(
            "「{name}」里有损坏的数据。没有损坏的部分已经保留。请重新下载这个文件，再从文件安装一次；也可以直接从网上下载剩下的部分。"
        )));
    }
    stats.seeded += taken.into_inner();
    stats.seeded_bytes += bytes.into_inner();
    Ok(left.into_inner().unwrap())
}
