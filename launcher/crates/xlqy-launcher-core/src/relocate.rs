//! 移动游戏目录: move the game root to another folder or drive (design
//! §4.10), crash-safe and resumable through `move.journal` next to the
//! launcher settings.
//!
//! ```text
//! plan     refuse if the game runs / another launcher or install is busy;
//!          check the target; pick rename (same volume) or copy (other volume)
//!          journal: state=planned
//! rename   from -> to (atomic)                         journal: state=copied
//! copy     from -> <to>.xlqy-moving, verify every installed version
//!          (full hash of current, sizes of previous), rename to <to>
//!                                                      journal: state=copied
//! switch   settings install_dir = to (atomic write)    journal: state=switched
//! cleanup  delete from (copy only), remove the journal
//! ```
//!
//! Recovery ([`recover`], at every start and before every operation):
//! `planned` → the old root is still the one in the settings: it is kept,
//! a partial copy is deleted (or, if the verified copy was already renamed
//! into place, the move goes on); `copied` / `switched` → the new root is
//! complete and verified: the move is finished. The old root is only ever
//! deleted after the settings point at the new, verified one, so a crash
//! never leaves a half-deleted old folder as the only copy.
//!
//! Saves are not in the game root (Electron `userData`, [`crate::paths`]),
//! so they never move. The shortcuts and the Windows uninstall entry name
//! the launcher, not the game root, so they stay valid.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};

use crate::error::{fail, Kind};
use crate::fsutil::{remove_tree, rename_retry, write_durable};
use crate::layout::Layout;
use crate::location::{self, Disk, Purpose, Rules};
use crate::progress::{Phase, Progress};
use crate::recovery::{load_manifest, recover_locked};
use crate::running::{running_versions, LauncherLock};
use crate::settings;
use crate::state;
use crate::verify::verify_tree;

pub const FORMAT: &str = "format=xlqy-move-1";
/// Suffix of the partial copy next to the target.
pub const PARTIAL_SUFFIX: &str = ".xlqy-moving";

/// `move.journal` next to `settings_file`.
pub fn journal_path(settings_file: &Path) -> PathBuf {
    settings_file.with_file_name("move.journal")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// Same volume: one atomic directory rename.
    Rename,
    /// Other volume: copy, verify, switch, delete the old folder.
    Copy,
}

impl Method {
    fn as_str(self) -> &'static str {
        match self {
            Self::Rename => "rename",
            Self::Copy => "copy",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Planned,
    Copied,
    Switched,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Copied => "copied",
            Self::Switched => "switched",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Journal {
    pub from: PathBuf,
    pub to: PathBuf,
    pub method: Method,
    pub state: State,
}

pub fn encode(j: &Journal) -> String {
    format!(
        "{FORMAT}\nfrom={}\nto={}\nmethod={}\nstate={}\n",
        j.from.display(),
        j.to.display(),
        j.method.as_str(),
        j.state.as_str()
    )
}

pub fn decode(text: &str) -> Result<Journal> {
    let mut lines = text.lines();
    ensure!(lines.next() == Some(FORMAT), "unknown move journal format");
    let (mut from, mut to, mut method, mut st) = (None, None, None, None);
    for line in lines.filter(|l| !l.is_empty()) {
        let (k, v) = line.split_once('=').context("move journal line without '='")?;
        match k {
            "from" => from = Some(PathBuf::from(v)),
            "to" => to = Some(PathBuf::from(v)),
            "method" => {
                method = Some(match v {
                    "rename" => Method::Rename,
                    "copy" => Method::Copy,
                    _ => bail!("unknown move method {v:?}"),
                })
            }
            "state" => {
                st = Some(match v {
                    "planned" => State::Planned,
                    "copied" => State::Copied,
                    "switched" => State::Switched,
                    _ => bail!("unknown move state {v:?}"),
                })
            }
            other => bail!("unknown move journal key {other:?}"),
        }
    }
    Ok(Journal {
        from: from.context("move journal: no from")?,
        to: to.context("move journal: no to")?,
        method: method.context("move journal: no method")?,
        state: st.context("move journal: no state")?,
    })
}

pub fn read_journal(path: &Path) -> Result<Option<Journal>> {
    match fs::read_to_string(path) {
        Ok(text) => decode(&text).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).context("read move journal"),
    }
}

fn write_journal(path: &Path, j: &Journal) -> Result<()> {
    write_durable(path, encode(j).as_bytes())
}

fn clear_journal(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).context("remove move journal"),
    }
}

/// Which volume a path is on (or would be on: the nearest existing
/// ancestor). Abstracted so tests can force either method.
pub trait Volumes {
    fn volume_of(&self, path: &Path) -> Option<String>;
}

/// The real volumes: `st_dev` on Unix, the volume mount point on Windows.
pub struct RealVolumes;

fn existing_ancestor(path: &Path) -> Option<PathBuf> {
    let mut p = path.to_path_buf();
    while !p.exists() {
        p = p.parent()?.to_path_buf();
    }
    Some(p)
}

impl Volumes for RealVolumes {
    #[cfg(unix)]
    fn volume_of(&self, path: &Path) -> Option<String> {
        use std::os::unix::fs::MetadataExt;
        let p = existing_ancestor(path)?;
        Some(fs::metadata(p).ok()?.dev().to_string())
    }

    #[cfg(windows)]
    fn volume_of(&self, path: &Path) -> Option<String> {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        use windows_sys::Win32::Storage::FileSystem::GetVolumePathNameW;
        let p = existing_ancestor(path)?;
        let wide: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut buf = vec![0u16; 1024];
        if unsafe { GetVolumePathNameW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } == 0 {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(std::ffi::OsString::from_wide(&buf[..len]).to_string_lossy().to_lowercase())
    }
}

/// Rename when both paths are known to be on one volume, else copy.
pub fn choose_method(from: Option<&str>, to: Option<&str>) -> Method {
    match (from, to) {
        (Some(a), Some(b)) if a == b => Method::Rename,
        _ => Method::Copy,
    }
}

/// Points right after each durable step. A test hook that returns an error
/// stops the move there with no cleanup at all, exactly like the process
/// being killed at that point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Journal written, nothing moved yet.
    Planned,
    /// Some files are in the partial copy.
    CopyingFile(usize),
    /// The partial copy is verified and renamed to the target (copy), or the
    /// root was renamed (rename); the journal still says `planned`.
    Placed,
    /// Journal says `copied`.
    Copied,
    /// Settings point at the target; journal still says `copied`.
    SettingsSwitched,
    /// Journal says `switched`.
    Switched,
    /// Part of the old root is deleted.
    OldPartlyDeleted,
}

pub trait Hooks {
    fn at(&self, _step: Step) -> Result<()> {
        Ok(())
    }
}

/// No test hooks; `XLQY_LAUNCHER_FAULT=move-<step>` still kills the
/// process for the scripted E2E ([`crate::fault`]).
pub struct NoHooks;
impl Hooks for NoHooks {}

fn hit(hooks: &dyn Hooks, step: Step) -> Result<()> {
    let name = match step {
        Step::Planned => "move-planned",
        Step::CopyingFile(_) => "move-copying",
        Step::Placed => "move-placed",
        Step::Copied => "move-copied",
        Step::SettingsSwitched => "move-settings",
        Step::Switched => "move-switched",
        Step::OldPartlyDeleted => "move-deleting",
    };
    crate::fault::hit(name);
    hooks.at(step)
}

/// One move request.
pub struct Request<'a> {
    pub settings_file: &'a Path,
    /// The new game root (already through [`location::resolve_choice`]).
    pub to: PathBuf,
    /// The launcher's own folders (never a target).
    pub launcher_owned: Vec<PathBuf>,
    pub threads: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    pub from: PathBuf,
    pub to: PathBuf,
    pub method: Method,
    pub bytes: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Recovered {
    Clean,
    /// The interrupted move was undone: the old root is in use.
    RolledBack(Journal),
    /// The interrupted move was finished: the new root is in use.
    Finished(Journal),
}

fn partial_dir(to: &Path) -> PathBuf {
    let mut name = to.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(PARTIAL_SUFFIX);
    to.with_file_name(name)
}

fn switch_settings(settings_file: &Path, to: &Path) -> Result<()> {
    let mut s = settings::load(settings_file)?;
    if s.install_dir != to {
        s.install_dir = to.to_path_buf();
        settings::save(settings_file, &s)?;
    }
    Ok(())
}

/// Delete the old root after a finished copy move. Never called before the
/// settings point at the new, verified root.
fn delete_old(j: &Journal, hooks: &dyn Hooks) -> Result<()> {
    if j.method == Method::Copy && j.from.exists() && !location::same_path(&j.from, &j.to) {
        // Versions first (the bulk), then the rest: a stop in between leaves
        // a partial old folder next to the complete new one, never alone.
        let versions = j.from.join("versions");
        if versions.exists() {
            remove_tree(&versions)?;
            hit(hooks, Step::OldPartlyDeleted)?;
        }
        remove_tree(&j.from)?;
    }
    Ok(())
}

fn finish(settings_file: &Path, mut j: Journal, hooks: &dyn Hooks) -> Result<Journal> {
    let journal = journal_path(settings_file);
    if j.state == State::Copied {
        switch_settings(settings_file, &j.to)?;
        hit(hooks, Step::SettingsSwitched)?;
        j.state = State::Switched;
        write_journal(&journal, &j)?;
        hit(hooks, Step::Switched)?;
    }
    delete_old(&j, hooks)?;
    clear_journal(&journal)?;
    Layout::new(&j.to).log(&format!("move: finished {} -> {}", j.from.display(), j.to.display()));
    Ok(j)
}

/// Finish or undo a move that was interrupted (crash, power loss, kill).
/// Idempotent; cheap when there is no journal.
pub fn recover(settings_file: &Path) -> Result<Recovered> {
    recover_with(settings_file, &NoHooks)
}

pub fn recover_with(settings_file: &Path, hooks: &dyn Hooks) -> Result<Recovered> {
    let journal = journal_path(settings_file);
    let Some(mut j) = read_journal(&journal)? else {
        return Ok(Recovered::Clean);
    };
    crate::logfile::write(&format!("move: recovering {:?} {} -> {}", j.state, j.from.display(), j.to.display()));
    if j.state == State::Planned {
        // The settings still name `from`. The target only exists once it
        // holds the complete, verified tree (rename is the last step of
        // the copy, and a same-volume rename is atomic).
        let placed = location::is_game_root(&j.to) && (j.method == Method::Copy || !location::is_game_root(&j.from));
        if !placed {
            if j.method == Method::Copy {
                remove_tree(&partial_dir(&j.to))?;
            }
            switch_settings(settings_file, &j.from)?;
            clear_journal(&journal)?;
            return Ok(Recovered::RolledBack(j));
        }
        j.state = State::Copied;
        write_journal(&journal, &j)?;
    }
    let j = finish(settings_file, j, hooks)?;
    Ok(Recovered::Finished(j))
}

fn is_cross_device(e: &std::io::Error) -> bool {
    // EXDEV (18) on Unix, ERROR_NOT_SAME_DEVICE (17) on Windows.
    e.kind() == std::io::ErrorKind::CrossesDevices
        || (cfg!(unix) && e.raw_os_error() == Some(18))
        || (cfg!(windows) && e.raw_os_error() == Some(17))
}

/// Files that are recreated on demand and may be locked: not copied.
fn skip_on_copy(rel: &Path) -> bool {
    rel == Path::new("state").join("launcher.lock")
}

/// Copy `src` into `dst` (which must not exist): files, directories and
/// symlinks, permissions kept (installed files are read-only). Directory
/// permissions are applied after their contents.
fn copy_tree(
    src: &Path,
    dst: &Path,
    rel: &Path,
    progress: &Progress,
    hooks: &dyn Hooks,
    copied: &mut usize,
) -> Result<()> {
    fs::create_dir_all(dst).with_context(|| format!("create {}", dst.display()))?;
    let mut entries: Vec<_> = fs::read_dir(src)
        .with_context(|| format!("read {}", src.display()))?
        .collect::<std::io::Result<_>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if progress.cancelled() {
            return Err(fail(Kind::Cancelled, "move cancelled"));
        }
        let name = entry.file_name();
        let (from, to, rel) = (entry.path(), dst.join(&name), rel.join(&name));
        if skip_on_copy(&rel) {
            continue;
        }
        let ty = entry.file_type()?;
        if ty.is_symlink() {
            copy_symlink(&from, &to)?;
        } else if ty.is_dir() {
            copy_tree(&from, &to, &rel, progress, hooks, copied)?;
        } else {
            let n = fs::copy(&from, &to).with_context(|| format!("copy {} to {}", from.display(), to.display()))?;
            progress.add_bytes(n);
            *copied += 1;
            hit(hooks, Step::CopyingFile(*copied))?;
        }
    }
    let perms = fs::metadata(src)?.permissions();
    fs::set_permissions(dst, perms).with_context(|| format!("permissions of {}", dst.display()))?;
    Ok(())
}

#[cfg(unix)]
fn copy_symlink(from: &Path, to: &Path) -> Result<()> {
    let target = fs::read_link(from)?;
    std::os::unix::fs::symlink(&target, to).with_context(|| format!("symlink {}", to.display()))
}

#[cfg(windows)]
fn copy_symlink(from: &Path, to: &Path) -> Result<()> {
    let target = fs::read_link(from)?;
    let made = if fs::metadata(from).is_ok_and(|m| m.is_dir()) {
        std::os::windows::fs::symlink_dir(&target, to)
    } else {
        std::os::windows::fs::symlink_file(&target, to)
    };
    made.with_context(|| format!("symlink {}", to.display()))
}

/// Every installed version of the copy matches its signed manifest (full
/// SHA-256 for `current`, kind + size for `previous`), and the install
/// state is byte-identical.
fn verify_copy(from: &Layout, copy: &Layout, threads: usize, progress: &Progress) -> Result<()> {
    // A root with versions but no commit yet has no state file either.
    if fs::read(from.state_file()).ok() != fs::read(copy.state_file()).ok() {
        return Err(fail(Kind::Integrity, "copied install state differs"));
    }
    let Some(st) = state::load(&copy.state_file())? else {
        return Ok(());
    };
    progress.set_phase(Phase::Verifying);
    for (v, full) in st.current.iter().map(|v| (v, true)).chain(st.previous.iter().map(|v| (v, false))) {
        let m = load_manifest(copy, v)?;
        if full {
            progress.reset(m.install_size, 0);
        }
        let bad = verify_tree(&copy.version_dir(v.build_seq), &m, full, threads, full.then_some(progress));
        if let Some(b) = bad.first() {
            return Err(fail(
                Kind::Integrity,
                format!("copy of version {} is damaged: {}: {}", v.build_seq, b.path, b.reason),
            ));
        }
    }
    Ok(())
}

/// Move the game root named in the settings to `req.to`.
pub fn move_game(
    req: &Request<'_>,
    disk: &dyn Disk,
    volumes: &dyn Volumes,
    progress: &Progress,
    hooks: &dyn Hooks,
) -> Result<Moved> {
    // An older interrupted move is settled first.
    recover_with(req.settings_file, hooks)?;
    let settings_now = settings::load(req.settings_file)?;
    let from = settings_now.install_dir.clone();
    let to = req.to.clone();
    let layout = Layout::new(&from);
    let installed = location::is_game_root(&from);

    // Refusals before anything is written.
    if installed && !running_versions(&layout).is_empty() {
        return Err(fail(Kind::GameRunning, "the game is running"));
    }
    let lock = if installed { Some(LauncherLock::acquire(&layout)?) } else { None };
    if installed {
        // An interrupted install is finished or undone before copying.
        recover_locked(&layout)?;
    }
    let method = choose_method(volumes.volume_of(&from).as_deref(), volumes.volume_of(&to).as_deref());
    let need = if installed && method == Method::Copy { location::tree_bytes(&from) } else { 0 };
    let rules = Rules::for_this_machine(req.launcher_owned.clone(), need);
    location::check(&to, &Purpose::Move { from: from.clone() }, &rules, disk).map_err(|p| p.into_error())?;

    if !installed {
        // Nothing installed yet: only the setting changes.
        drop(lock);
        switch_settings(req.settings_file, &to)?;
        return Ok(Moved { from, to, method, bytes: 0 });
    }

    let journal = journal_path(req.settings_file);
    let mut j = Journal { from: from.clone(), to: to.clone(), method, state: State::Planned };
    write_journal(&journal, &j)?;
    layout.log(&format!("move: {} -> {} ({})", from.display(), to.display(), method.as_str()));
    hit(hooks, Step::Planned)?;
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    // The target is missing or empty (checked); an empty folder makes way.
    if to.exists() {
        fs::remove_dir(&to).with_context(|| format!("remove empty {}", to.display()))?;
    }

    let mut bytes = 0;
    if method == Method::Rename {
        // Windows cannot rename a folder with an open file in it.
        drop(lock);
        match rename_retry(&from, &to) {
            Ok(()) => hit(hooks, Step::Placed)?,
            Err(e) if is_cross_device(&e) => {
                // A volume probe that was wrong (e.g. a mount point): copy.
                j.method = Method::Copy;
                write_journal(&journal, &j)?;
                let lock = LauncherLock::acquire(&layout)?;
                bytes = copy_or_undo(&from, &to, &journal, req.threads, progress, hooks)?;
                drop(lock);
            }
            Err(e) => {
                clear_journal(&journal)?;
                return Err(anyhow::Error::new(e).context(format!("rename {} to {}", from.display(), to.display())));
            }
        }
    } else {
        bytes = copy_or_undo(&from, &to, &journal, req.threads, progress, hooks)?;
        drop(lock);
    }
    j.state = State::Copied;
    write_journal(&journal, &j)?;
    hit(hooks, Step::Copied)?;
    progress.set_phase(Phase::Committing);
    let j = finish(req.settings_file, j, hooks)?;
    progress.set_phase(Phase::Done);
    Ok(Moved { from: j.from, to: j.to, method: j.method, bytes })
}

/// Copy into the partial folder, verify, rename into place. On failure or
/// cancel the partial copy is removed and the journal cleared: the old
/// root was never touched. A simulated crash ([`Crash`]) leaves everything
/// as it is, for [`recover`] to deal with.
fn copy_or_undo(
    from: &Path,
    to: &Path,
    journal: &Path,
    threads: usize,
    progress: &Progress,
    hooks: &dyn Hooks,
) -> Result<u64> {
    let partial = partial_dir(to);
    let result = (|| -> Result<u64> {
        remove_tree(&partial)?;
        progress.set_phase(Phase::Moving);
        progress.reset(location::tree_bytes(from), 0);
        let mut copied = 0;
        copy_tree(from, &partial, Path::new(""), progress, hooks, &mut copied)?;
        let bytes = progress.done_bytes.load(std::sync::atomic::Ordering::Relaxed);
        verify_copy(&Layout::new(from), &Layout::new(&partial), threads, progress)?;
        Ok(bytes)
    })();
    let bytes = match result {
        Ok(bytes) => bytes,
        Err(e) if e.downcast_ref::<Crash>().is_some() => return Err(e),
        Err(e) => {
            // Cancel, a full disk, a damaged copy: undo.
            if let Err(cleanup) = remove_tree(&partial) {
                crate::logfile::write(&format!("move: partial copy not removed: {cleanup:#}"));
            }
            clear_journal(journal)?;
            Layout::new(from).log(&format!("move: undone: {e:#}"));
            return Err(e);
        }
    };
    rename_retry(&partial, to).with_context(|| format!("rename {} to {}", partial.display(), to.display()))?;
    hit(hooks, Step::Placed)?;
    Ok(bytes)
}

/// Error a test hook returns to stop a move as if the process had died.
#[derive(Debug)]
pub struct Crash(pub Step);

impl std::fmt::Display for Crash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "simulated crash at {:?}", self.0)
    }
}

impl std::error::Error for Crash {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FakeDisk;
    impl Disk for FakeDisk {
        fn free_space(&self, _: &Path) -> Option<u64> {
            Some(u64::MAX / 2)
        }
        fn probe_write(&self, _: &Path) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Same volume (`true`) or two volumes, whatever the real disk says.
    struct FakeVolumes(bool);
    impl Volumes for FakeVolumes {
        fn volume_of(&self, path: &Path) -> Option<String> {
            Some(if self.0 || !path.to_string_lossy().contains("D盘") { "c".into() } else { "d".into() })
        }
    }

    /// "Kills the process" at the first step matching `at`.
    struct CrashAt {
        at: Step,
        seen: RefCell<Vec<Step>>,
    }
    impl Hooks for CrashAt {
        fn at(&self, step: Step) -> Result<()> {
            self.seen.borrow_mut().push(step);
            if step == self.at {
                return Err(anyhow::Error::new(Crash(step)));
            }
            Ok(())
        }
    }

    /// Records every step, never crashes.
    #[derive(Default)]
    struct Steps(RefCell<Vec<Step>>);
    impl Hooks for Steps {
        fn at(&self, step: Step) -> Result<()> {
            self.0.borrow_mut().push(step);
            Ok(())
        }
    }

    const FILES: &[(&str, &[u8])] = &[
        ("versions/1/app/game.exe", b"exe"),
        ("versions/1/content/data/苗疆.xmap", b"map map map"),
        ("versions/1/content/assets/a.png", b"png bytes"),
        ("state/mirrors.txt", b"format=xlqy-launcher-mirrors-1\n"),
        ("state/manifests/0a.xsg", b"signed manifest"),
    ];

    struct Fx {
        _dir: tempfile::TempDir,
        settings: PathBuf,
        old: PathBuf,
        new: PathBuf,
    }

    impl Fx {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let old = dir.path().join("C盘/XLQY/game");
            let new = dir.path().join("D盘/游戏/仙侣奇缘2");
            for (rel, bytes) in FILES {
                let p = old.join(rel);
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(p, bytes).unwrap();
            }
            let settings = dir.path().join("launcher/settings.txt");
            let s = settings::Settings { install_dir: old.clone(), ..Default::default() };
            settings::save(&settings, &s).unwrap();
            Self { _dir: dir, settings, old, new }
        }

        fn request(&self) -> Request<'_> {
            Request { settings_file: &self.settings, to: self.new.clone(), launcher_owned: Vec::new(), threads: 2 }
        }

        fn configured(&self) -> PathBuf {
            settings::load(&self.settings).unwrap().install_dir
        }

        fn complete(root: &Path) -> bool {
            FILES.iter().all(|(rel, bytes)| fs::read(root.join(rel)).is_ok_and(|b| b == *bytes))
        }
    }

    fn quiet() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let dir = std::env::temp_dir().join(format!("xlqy-relocate-test-logs-{}", std::process::id()));
            std::env::set_var(crate::logfile::ENV, dir);
        });
    }

    #[test]
    fn same_volume_renames_and_other_volume_copies() {
        // Arrange
        let cases = [(Some("c:\\"), Some("c:\\")), (Some("c:\\"), Some("d:\\")), (None, Some("c:\\"))];

        // Act
        let methods = cases.map(|(a, b)| choose_method(a, b));

        // Assert
        assert_eq!(methods, [Method::Rename, Method::Copy, Method::Copy]);
    }

    #[test]
    fn the_real_volume_probe_sees_one_volume_for_siblings_in_a_temp_dir() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        fs::create_dir_all(&a).unwrap();

        // Act
        let (va, vb) = (RealVolumes.volume_of(&a), RealVolumes.volume_of(&dir.path().join("not/yet/b")));

        // Assert
        assert!(va.is_some());
        assert_eq!(va, vb);
    }

    #[test]
    fn journal_round_trips_with_a_chinese_path() {
        // Arrange
        let j = Journal {
            from: PathBuf::from("/a/XLQY"),
            to: PathBuf::from("/b/游戏/仙侣奇缘2"),
            method: Method::Copy,
            state: State::Switched,
        };

        // Act
        let back = decode(&encode(&j)).unwrap();

        // Assert
        assert_eq!(back, j);
    }

    #[test]
    fn a_full_copy_move_switches_the_settings_and_removes_the_old_root() {
        // Arrange
        quiet();
        let fx = Fx::new();
        let steps = Steps::default();

        // Act
        let moved = move_game(&fx.request(), &FakeDisk, &FakeVolumes(false), &Progress::default(), &steps).unwrap();

        // Assert
        assert_eq!(moved.method, Method::Copy);
        assert_eq!(fx.configured(), fx.new);
        assert!(Fx::complete(&fx.new));
        assert!(!fx.old.exists());
        assert!(!journal_path(&fx.settings).exists());
        assert!(!partial_dir(&fx.new).exists());
        assert_eq!(
            steps.0.borrow().iter().filter(|s| !matches!(s, Step::CopyingFile(_))).copied().collect::<Vec<_>>(),
            [Step::Planned, Step::Placed, Step::Copied, Step::SettingsSwitched, Step::Switched, Step::OldPartlyDeleted]
        );
    }

    #[test]
    fn a_same_volume_move_is_one_rename() {
        // Arrange
        quiet();
        let fx = Fx::new();

        // Act
        let moved = move_game(&fx.request(), &FakeDisk, &FakeVolumes(true), &Progress::default(), &NoHooks).unwrap();

        // Assert
        assert_eq!((moved.method, moved.bytes), (Method::Rename, 0));
        assert_eq!(fx.configured(), fx.new);
        assert!(Fx::complete(&fx.new));
        assert!(!fx.old.exists());
    }

    /// Kill the move right after `at`, then start again: exactly one
    /// complete root, and the settings name it.
    fn crash_then_recover(same_volume: bool, at: Step) -> (Recovered, Fx) {
        quiet();
        let fx = Fx::new();
        let hooks = CrashAt { at, seen: RefCell::new(Vec::new()) };
        let err = move_game(&fx.request(), &FakeDisk, &FakeVolumes(same_volume), &Progress::default(), &hooks).unwrap_err();
        assert!(err.downcast_ref::<Crash>().is_some(), "{at:?}: {err:#}");
        // Right after the crash: a complete copy exists somewhere.
        assert!(Fx::complete(&fx.old) || Fx::complete(&fx.new), "{at:?}: no complete copy after the crash");
        // A copy move never lets the settings name an incomplete root (a
        // rename has one window, between the rename and the settings
        // switch, that only recovery closes).
        if !same_volume {
            assert!(Fx::complete(&fx.configured()), "{at:?}: settings name an incomplete root");
        }
        let r = recover(&fx.settings).unwrap();
        assert!(Fx::complete(&fx.configured()), "{at:?}: settings name an incomplete root after recovery");
        (r, fx)
    }

    #[test]
    fn a_crash_after_each_copy_step_leaves_one_working_root() {
        let rolled_back = [Step::Planned, Step::CopyingFile(1), Step::CopyingFile(3)];
        let finished = [Step::Placed, Step::Copied, Step::SettingsSwitched, Step::Switched, Step::OldPartlyDeleted];
        for at in rolled_back.into_iter().chain(finished) {
            // Arrange + Act
            let (r, fx) = crash_then_recover(false, at);

            // Assert
            assert!(!journal_path(&fx.settings).exists(), "{at:?}");
            assert!(!partial_dir(&fx.new).exists(), "{at:?}");
            if rolled_back.contains(&at) {
                assert!(matches!(r, Recovered::RolledBack(_)), "{at:?}: {r:?}");
                assert_eq!(fx.configured(), fx.old, "{at:?}");
                assert!(Fx::complete(&fx.old), "{at:?}");
                assert!(!fx.new.exists(), "{at:?}");
            } else {
                assert!(matches!(r, Recovered::Finished(_)), "{at:?}: {r:?}");
                assert_eq!(fx.configured(), fx.new, "{at:?}");
                assert!(Fx::complete(&fx.new), "{at:?}");
                assert!(!fx.old.exists(), "{at:?}");
            }
        }
    }

    #[test]
    fn a_crash_after_each_rename_step_leaves_one_working_root() {
        for at in [Step::Planned, Step::Placed, Step::Copied, Step::SettingsSwitched, Step::Switched] {
            // Arrange + Act
            let (r, fx) = crash_then_recover(true, at);

            // Assert
            let expect = if at == Step::Planned { &fx.old } else { &fx.new };
            assert_eq!(&fx.configured(), expect, "{at:?}: {r:?}");
            assert!(Fx::complete(expect), "{at:?}");
            assert!(!journal_path(&fx.settings).exists(), "{at:?}");
        }
    }

    #[test]
    fn a_rolled_back_move_can_be_run_again() {
        // Arrange
        let (_, fx) = crash_then_recover(false, Step::CopyingFile(2));

        // Act
        let moved = move_game(&fx.request(), &FakeDisk, &FakeVolumes(false), &Progress::default(), &NoHooks).unwrap();

        // Assert
        assert_eq!(moved.to, fx.new);
        assert_eq!(fx.configured(), fx.new);
        assert!(Fx::complete(&fx.new) && !fx.old.exists());
    }

    /// Cancels through the shared progress at the `n`-th copied file.
    struct CancelAt<'a>(&'a Progress, usize);
    impl Hooks for CancelAt<'_> {
        fn at(&self, step: Step) -> Result<()> {
            if step == Step::CopyingFile(self.1) {
                self.0.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            Ok(())
        }
    }

    #[test]
    fn cancel_midway_removes_the_partial_copy_and_keeps_the_old_root() {
        // Arrange
        quiet();
        let fx = Fx::new();
        let progress = Progress::default();

        // Act
        let err = move_game(&fx.request(), &FakeDisk, &FakeVolumes(false), &progress, &CancelAt(&progress, 2)).unwrap_err();

        // Assert
        assert_eq!(crate::error::kind_of(&err), Kind::Cancelled);
        assert_eq!(fx.configured(), fx.old);
        assert!(Fx::complete(&fx.old));
        assert!(!fx.new.exists() && !partial_dir(&fx.new).exists());
        assert!(!journal_path(&fx.settings).exists());
    }

    #[test]
    fn a_running_game_refuses_the_move() {
        // Arrange
        quiet();
        let fx = Fx::new();
        let version = Layout::new(&fx.old).version_dir(1);
        let _held = crate::running::hold_in_use(&version).unwrap();

        // Act
        let err = move_game(&fx.request(), &FakeDisk, &FakeVolumes(false), &Progress::default(), &NoHooks).unwrap_err();

        // Assert
        assert_eq!(crate::error::kind_of(&err), Kind::GameRunning);
        assert_eq!(fx.configured(), fx.old);
        assert!(!fx.new.exists());
    }

    #[test]
    fn another_launcher_holding_the_root_refuses_the_move() {
        // Arrange
        quiet();
        let fx = Fx::new();
        let _busy = LauncherLock::acquire(&Layout::new(&fx.old)).unwrap();

        // Act
        let err = move_game(&fx.request(), &FakeDisk, &FakeVolumes(false), &Progress::default(), &NoHooks).unwrap_err();

        // Assert
        assert_eq!(crate::error::kind_of(&err), Kind::Busy);
        assert!(!journal_path(&fx.settings).exists());
    }

    #[test]
    fn a_non_empty_target_is_refused_before_anything_is_written() {
        // Arrange
        quiet();
        let fx = Fx::new();
        fs::create_dir_all(&fx.new).unwrap();
        fs::write(fx.new.join("别人的文件.txt"), b"keep me").unwrap();

        // Act
        let err = move_game(&fx.request(), &FakeDisk, &FakeVolumes(false), &Progress::default(), &NoHooks).unwrap_err();

        // Assert
        assert!(format!("{err:#}").contains("不是空的"), "{err:#}");
        assert_eq!(fs::read(fx.new.join("别人的文件.txt")).unwrap(), b"keep me");
        assert!(!journal_path(&fx.settings).exists());
    }

    #[test]
    fn without_an_install_only_the_setting_changes() {
        // Arrange
        quiet();
        let fx = Fx::new();
        fs::remove_dir_all(&fx.old).unwrap();

        // Act
        let moved = move_game(&fx.request(), &FakeDisk, &FakeVolumes(false), &Progress::default(), &NoHooks).unwrap();

        // Assert
        assert_eq!(moved.bytes, 0);
        assert_eq!(fx.configured(), fx.new);
        assert!(!journal_path(&fx.settings).exists());
    }
}
