//! Where the game goes (安装位置, design §4.10): the folder the player picks
//! at first install or as the target of 移动游戏目录, and the checks it must
//! pass before anything is written there.
//!
//! A game root is a folder the launcher owns (uninstall deletes it), so a
//! picked folder that already holds other files is never used as is: the
//! game goes into an `XLQY` subfolder of it ([`resolve_choice`]).
//!
//! Disk access goes through [`Disk`] so the checks are testable without a
//! full or read-only disk.

use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Subfolder used when the picked folder is not empty (or a drive root).
pub const SUBFOLDER: &str = "XLQY";

const GIB: u64 = 1024 * 1024 * 1024;

/// Free space a first install needs before the manifest is known: the
/// download or the files it comes from, the game tree and the pictures made
/// at install time. With the margin it is the 18 GB of the guides, a little
/// more than what the install itself asks for (`install.rs`, exact, once it
/// has the manifest).
pub const FIRST_INSTALL_BYTES: u64 = 16_350_000_000;

/// Margin on top of what an operation needs: 10%, at least 256 MiB.
pub fn with_margin(bytes: u64) -> u64 {
    bytes + (bytes / 10).max(256 * 1024 * 1024)
}

/// Disk queries behind the checks.
pub trait Disk {
    /// Bytes available to this user on the volume that would hold `path`
    /// (which may not exist yet).
    fn free_space(&self, path: &Path) -> Option<u64>;
    /// Can this user create `dir` and write a file in it? Leaves nothing
    /// behind.
    fn probe_write(&self, dir: &Path) -> std::io::Result<()>;
}

/// The real file system.
pub struct RealDisk;

impl Disk for RealDisk {
    fn free_space(&self, path: &Path) -> Option<u64> {
        crate::fsutil::free_space(path)
    }

    fn probe_write(&self, dir: &Path) -> std::io::Result<()> {
        // Remember which ancestors this probe creates, to remove them again.
        let mut created = Vec::new();
        let mut p = dir.to_path_buf();
        while !p.exists() {
            created.push(p.clone());
            match p.parent() {
                Some(parent) => p = parent.to_path_buf(),
                None => break,
            }
        }
        let result = (|| {
            fs::create_dir_all(dir)?;
            let probe = dir.join(format!(".xlqy-write-test-{}", std::process::id()));
            fs::write(&probe, b"xlqy")?;
            fs::remove_file(&probe)
        })();
        for d in &created {
            let _ = fs::remove_dir(d); // innermost first; only if empty
        }
        result
    }
}

/// Why a folder cannot hold the game. `Display` is the Chinese message the
/// launcher shows (translated with the launcher tables).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    NotAbsolute,
    UnsupportedCharacters,
    DriveRoot,
    SystemFolder(PathBuf),
    ProgramFilesNotWritable,
    InsideLauncher,
    SameAsCurrent,
    InsideCurrent,
    NotAFolder,
    NotEmpty,
    NotWritable(String),
    NotEnoughSpace { need: u64, free: u64 },
}

/// As the Windows Explorer counts them.
pub fn gb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / GIB as f64)
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAbsolute => write!(f, "请选择一个完整的文件夹路径。"),
            Self::UnsupportedCharacters => write!(f, "路径中有不支持的字符（换行），请换一个文件夹。"),
            Self::DriveRoot => write!(f, "不能直接装在磁盘根目录，请在里面新建一个文件夹（例如 XLQY）。"),
            Self::SystemFolder(dir) => write!(f, "不能装在系统文件夹（{}）里，请换一个位置。", dir.display()),
            Self::ProgramFilesNotWritable => {
                write!(f, "Program Files 需要管理员权限才能写入，请换一个位置，例如 D 盘。")
            }
            Self::InsideLauncher => write!(f, "不能装在启动器自己的文件夹里，请换一个位置。"),
            Self::SameAsCurrent => write!(f, "这就是现在的游戏目录，不需要移动。"),
            Self::InsideCurrent => write!(f, "新位置不能在现在的游戏目录里面，请换一个位置。"),
            Self::NotAFolder => write!(f, "这个位置已经有一个同名文件，请换一个位置。"),
            Self::NotEmpty => write!(f, "这个文件夹不是空的，请选择一个空文件夹或新文件夹。"),
            Self::NotWritable(why) => write!(f, "无法写入这个文件夹（{}）。请换一个位置，或检查权限和杀毒软件。", why),
            Self::NotEnoughSpace { need, free } => write!(
                f,
                "磁盘空间不足：需要约 {} GB，这个磁盘只剩 {} GB。请释放空间或换一个磁盘。",
                gb(*need),
                gb(*free)
            ),
        }
    }
}

impl std::error::Error for Problem {}

impl Problem {
    /// The launcher error kind for front-ends that classify failures.
    pub fn kind(&self) -> crate::error::Kind {
        use crate::error::Kind;
        match self {
            Self::NotEnoughSpace { .. } => Kind::DiskFull,
            Self::NotWritable(_) | Self::ProgramFilesNotWritable => Kind::Permission,
            _ => Kind::Config,
        }
    }

    /// As a classified launcher error (the Chinese text is the detail).
    pub fn into_error(self) -> anyhow::Error {
        crate::error::fail(self.kind(), self.to_string())
    }
}

/// What the checked folder is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// First install: an empty or missing folder, or an existing game root
    /// (installing again over it).
    Install,
    /// Target of 移动游戏目录 from the game root `from`: missing or empty.
    Move { from: PathBuf },
}

/// Everything [`check`] compares against, besides the disk.
#[derive(Clone, Debug, Default)]
pub struct Rules {
    /// Never inside these (Windows directory, ...).
    pub system: Vec<PathBuf>,
    /// Inside these only if the folder is writable (Program Files).
    pub admin_only: Vec<PathBuf>,
    /// The launcher's own folders ([`crate::paths::InstallPaths::launcher_owned`]).
    pub launcher: Vec<PathBuf>,
    /// Bytes the operation will write (0: no space check, e.g. a rename on
    /// the same volume). [`with_margin`] is added.
    pub need_bytes: u64,
}

fn env_paths(names: &[&str]) -> Vec<PathBuf> {
    names
        .iter()
        .filter_map(std::env::var_os)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .collect()
}

impl Rules {
    /// This machine's system folders plus `launcher`.
    pub fn for_this_machine(launcher: Vec<PathBuf>, need_bytes: u64) -> Self {
        let (system, admin_only) = if cfg!(windows) {
            let mut system = env_paths(&["SystemRoot", "windir"]);
            if system.is_empty() {
                system.push(PathBuf::from("C:\\Windows"));
            }
            let mut admin = env_paths(&["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]);
            if admin.is_empty() {
                admin.push(PathBuf::from("C:\\Program Files"));
                admin.push(PathBuf::from("C:\\Program Files (x86)"));
            }
            (system, admin)
        } else {
            let system = ["/System", "/usr", "/bin", "/sbin", "/etc", "/dev", "/Library"]
                .iter()
                .map(PathBuf::from)
                .collect();
            (system, Vec::new())
        };
        Self { system, admin_only, launcher, need_bytes }
    }
}

/// Path components compared the way this platform's file system does
/// (Windows: case-insensitive, either slash).
fn norm(path: &Path) -> Vec<String> {
    path.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| {
            let s = c.as_os_str().to_string_lossy().replace('/', "\\");
            if cfg!(windows) {
                s.to_lowercase()
            } else {
                s
            }
        })
        .collect()
}

/// Is `path` equal to `dir` or inside it?
pub fn is_within(path: &Path, dir: &Path) -> bool {
    let (p, d) = (norm(path), norm(dir));
    !d.is_empty() && p.len() >= d.len() && p[..d.len()] == d[..]
}

/// Same folder (component-wise, case-insensitive on Windows)?
pub fn same_path(a: &Path, b: &Path) -> bool {
    norm(a) == norm(b)
}

/// `C:\`, `D:\`, `/`, `\\server\share\`: no folder below the volume.
pub fn is_volume_root(path: &Path) -> bool {
    path.components()
        .filter(|c| !matches!(c, Component::Prefix(_) | Component::RootDir | Component::CurDir))
        .count()
        == 0
}

/// A launcher game root: has `state/` or `versions/`.
pub fn is_game_root(dir: &Path) -> bool {
    dir.join("state").join("installed.xst").is_file() || dir.join("versions").is_dir()
}

/// Entries the launcher creates in a game root ([`crate::layout::Layout`]).
pub(crate) const GAME_ROOT_ENTRIES: &[&str] = &["versions", "staging", "state", "logs"];

/// What a first install that stopped (disk full, cancelled) leaves: only the
/// launcher's own entries. The next one goes on there.
fn is_unfinished_install(dir: &Path) -> bool {
    dir.join("state").is_dir()
        && fs::read_dir(dir).is_ok_and(|mut entries| {
            entries.all(|e| e.is_ok_and(|e| GAME_ROOT_ENTRIES.iter().any(|name| e.file_name() == *name)))
        })
}

fn is_empty_dir(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut it| it.next().is_none())
}

/// The game root for a folder the player picked in the folder picker: the
/// folder itself when it is missing, empty or already a game root (also one
/// whose first install stopped);
/// otherwise (other files in it, or a drive root) its `XLQY` subfolder.
pub fn resolve_choice(picked: &Path) -> PathBuf {
    if is_volume_root(picked) {
        return picked.join(SUBFOLDER);
    }
    if !picked.exists() || is_empty_dir(picked) || is_game_root(picked) || is_unfinished_install(picked) {
        return picked.to_path_buf();
    }
    picked.join(SUBFOLDER)
}

/// Check `path` as the game root for `purpose`. Nothing is left behind on
/// disk. Non-ASCII (Chinese) paths are fine.
pub fn check(path: &Path, purpose: &Purpose, rules: &Rules, disk: &dyn Disk) -> Result<(), Problem> {
    let text = path.to_string_lossy();
    if text.contains('\n') || text.contains('\r') {
        return Err(Problem::UnsupportedCharacters);
    }
    if !path.is_absolute() {
        return Err(Problem::NotAbsolute);
    }
    if is_volume_root(path) {
        return Err(Problem::DriveRoot);
    }
    if let Some(sys) = rules.system.iter().find(|s| is_within(path, s)) {
        return Err(Problem::SystemFolder(sys.clone()));
    }
    if rules.launcher.iter().any(|l| is_within(path, l)) {
        return Err(Problem::InsideLauncher);
    }
    if let Purpose::Move { from } = purpose {
        if same_path(path, from) {
            return Err(Problem::SameAsCurrent);
        }
        if is_within(path, from) {
            return Err(Problem::InsideCurrent);
        }
    }
    if path.exists() {
        if !path.is_dir() {
            return Err(Problem::NotAFolder);
        }
        let reuse = matches!(purpose, Purpose::Install) && (is_game_root(path) || is_unfinished_install(path));
        if !reuse && !is_empty_dir(path) {
            return Err(Problem::NotEmpty);
        }
    }
    if let Err(e) = disk.probe_write(path) {
        return Err(if rules.admin_only.iter().any(|a| is_within(path, a)) {
            Problem::ProgramFilesNotWritable
        } else {
            Problem::NotWritable(e.to_string())
        });
    }
    if rules.need_bytes > 0 {
        let need = with_margin(rules.need_bytes);
        if let Some(free) = disk.free_space(path) {
            if free < need {
                return Err(Problem::NotEnoughSpace { need, free });
            }
        }
    }
    Ok(())
}

/// Front-end check of a first-install location (Setup's 安装 button, the
/// CLI): [`check`] with the free space a first install needs, none when
/// `dir` already holds the game (Setup over an install updates it) or a part
/// of it (the install itself knows what is still missing).
pub fn check_first_install(dir: &Path, launcher_owned: Vec<PathBuf>, disk: &dyn Disk) -> Result<(), Problem> {
    let need = if is_game_root(dir) || is_unfinished_install(dir) { 0 } else { FIRST_INSTALL_BYTES };
    check(dir, &Purpose::Install, &Rules::for_this_machine(launcher_owned, need), disk)
}

/// Total bytes of the regular files under `dir` (symlinks not followed).
pub fn tree_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => tree_bytes(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Disk with a fixed free space and an optional write failure.
    struct FakeDisk {
        free: Option<u64>,
        writable: bool,
        probes: Cell<usize>,
    }

    impl FakeDisk {
        fn roomy() -> Self {
            Self { free: Some(100 * GIB), writable: true, probes: Cell::new(0) }
        }
    }

    impl Disk for FakeDisk {
        fn free_space(&self, _: &Path) -> Option<u64> {
            self.free
        }
        fn probe_write(&self, _: &Path) -> std::io::Result<()> {
            self.probes.set(self.probes.get() + 1);
            if self.writable {
                Ok(())
            } else {
                Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "access denied"))
            }
        }
    }

    fn rules(base: &Path) -> Rules {
        Rules {
            system: vec![base.join("Windows")],
            admin_only: vec![base.join("Program Files")],
            launcher: vec![base.join("Programs/XLQY"), base.join("Data/launcher")],
            need_bytes: FIRST_INSTALL_BYTES,
        }
    }

    #[test]
    fn a_chinese_path_on_another_drive_is_accepted() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("游戏").join("仙侣奇缘2");

        // Act
        let result = check(&target, &Purpose::Install, &rules(dir.path()), &FakeDisk::roomy());

        // Assert
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn a_chinese_path_is_really_writable_and_the_probe_leaves_nothing() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("游戏目录").join("仙侣奇缘2");

        // Act
        let result = RealDisk.probe_write(&target);

        // Assert
        assert!(result.is_ok(), "{result:?}");
        assert!(!dir.path().join("游戏目录").exists(), "probe must remove the folders it made");
    }

    #[test]
    fn a_too_small_disk_is_refused_with_both_sizes() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let disk = FakeDisk { free: Some(2 * GIB), ..FakeDisk::roomy() };

        // Act
        let result = check(&dir.path().join("XLQY"), &Purpose::Install, &rules(dir.path()), &disk);

        // Assert
        let need = with_margin(FIRST_INSTALL_BYTES);
        assert_eq!(result, Err(Problem::NotEnoughSpace { need, free: 2 * GIB }));
        let text = result.unwrap_err().to_string();
        assert!(text.contains("磁盘空间不足") && text.contains("2.0 GB"), "{text}");
    }

    #[test]
    fn a_stopped_first_install_goes_on_in_its_folder() {
        // Arrange: what is left after a full disk; and the same beside a letter.
        let dir = tempfile::tempdir().unwrap();
        let (stopped, mine) = (dir.path().join("game"), dir.path().join("mine"));
        for root in [&stopped, &mine] {
            for name in ["state", "logs", "staging/blobs"] {
                fs::create_dir_all(root.join(name)).unwrap();
            }
        }
        fs::write(mine.join("letter.txt"), "mine").unwrap();

        // Act
        let goes_on = check_first_install(&stopped, Vec::new(), &FakeDisk { free: Some(GIB), ..FakeDisk::roomy() });
        let refused = check_first_install(&mine, Vec::new(), &FakeDisk::roomy());

        // Assert
        assert_eq!((goes_on, refused), (Ok(()), Err(Problem::NotEmpty)));
        assert_eq!((resolve_choice(&stopped), resolve_choice(&mine)), (stopped, mine.join(SUBFOLDER)));
    }

    #[test]
    fn no_space_check_when_nothing_is_written() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let disk = FakeDisk { free: Some(0), ..FakeDisk::roomy() };
        let mut r = rules(dir.path());
        r.need_bytes = 0;

        // Act
        let result = check(&dir.path().join("XLQY"), &Purpose::Install, &r, &disk);

        // Assert
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn the_windows_folder_is_forbidden_even_when_writable() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Windows").join("XLQY");

        // Act
        let result = check(&target, &Purpose::Install, &rules(dir.path()), &FakeDisk::roomy());

        // Assert
        assert_eq!(result, Err(Problem::SystemFolder(dir.path().join("Windows"))));
    }

    #[test]
    fn program_files_is_refused_only_when_not_writable() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Program Files").join("XLQY");
        let locked = FakeDisk { writable: false, ..FakeDisk::roomy() };

        // Act
        let refused = check(&target, &Purpose::Install, &rules(dir.path()), &locked);
        let allowed = check(&target, &Purpose::Install, &rules(dir.path()), &FakeDisk::roomy());

        // Assert
        assert_eq!(refused, Err(Problem::ProgramFilesNotWritable));
        assert_eq!(allowed, Ok(()));
    }

    #[test]
    fn a_drive_root_is_refused() {
        // Arrange
        let root = if cfg!(windows) { PathBuf::from("D:\\") } else { PathBuf::from("/") };

        // Act
        let result = check(&root, &Purpose::Install, &Rules::default(), &FakeDisk::roomy());

        // Assert
        assert_eq!(result, Err(Problem::DriveRoot));
    }

    #[test]
    fn the_launchers_own_folder_is_refused() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Data/launcher/game");

        // Act
        let result = check(&target, &Purpose::Install, &rules(dir.path()), &FakeDisk::roomy());

        // Assert
        assert_eq!(result, Err(Problem::InsideLauncher));
    }

    #[test]
    fn a_relative_path_is_refused() {
        // Arrange
        let target = Path::new("games/XLQY");

        // Act
        let result = check(target, &Purpose::Install, &Rules::default(), &FakeDisk::roomy());

        // Assert
        assert_eq!(result, Err(Problem::NotAbsolute));
    }

    #[test]
    fn an_unwritable_folder_is_refused_with_the_reason() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let disk = FakeDisk { writable: false, ..FakeDisk::roomy() };

        // Act
        let result = check(&dir.path().join("XLQY"), &Purpose::Install, &rules(dir.path()), &disk);

        // Assert
        assert!(matches!(&result, Err(Problem::NotWritable(why)) if why.contains("access denied")), "{result:?}");
    }

    #[test]
    fn a_non_empty_folder_is_refused_but_an_installed_game_root_is_reused() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("Documents");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("letter.txt"), b"hi").unwrap();
        let game = dir.path().join("XLQY");
        fs::create_dir_all(game.join("versions/3")).unwrap();

        // Act
        let other_result = check(&other, &Purpose::Install, &rules(dir.path()), &FakeDisk::roomy());
        let game_result = check(&game, &Purpose::Install, &rules(dir.path()), &FakeDisk::roomy());

        // Assert
        assert_eq!(other_result, Err(Problem::NotEmpty));
        assert_eq!(game_result, Ok(()));
    }

    #[test]
    fn a_move_target_must_differ_from_and_not_lie_inside_the_current_root() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("XLQY");
        fs::create_dir_all(from.join("versions/1")).unwrap();
        let purpose = Purpose::Move { from: from.clone() };

        // Act
        let same = check(&from, &purpose, &rules(dir.path()), &FakeDisk::roomy());
        let inside = check(&from.join("sub"), &purpose, &rules(dir.path()), &FakeDisk::roomy());

        // Assert
        assert_eq!(same, Err(Problem::SameAsCurrent));
        assert_eq!(inside, Err(Problem::InsideCurrent));
    }

    #[test]
    fn a_move_never_reuses_another_game_root() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("Old");
        fs::create_dir_all(other.join("versions/1")).unwrap();
        let purpose = Purpose::Move { from: dir.path().join("XLQY") };

        // Act
        let result = check(&other, &purpose, &rules(dir.path()), &FakeDisk::roomy());

        // Assert
        assert_eq!(result, Err(Problem::NotEmpty));
    }

    #[test]
    fn a_picked_folder_with_other_files_gets_an_xlqy_subfolder() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let games = dir.path().join("Games");
        fs::create_dir_all(games.join("Other Game")).unwrap();
        let empty = dir.path().join("空文件夹");
        fs::create_dir_all(&empty).unwrap();

        // Act
        let busy = resolve_choice(&games);
        let fresh = resolve_choice(&empty);
        let missing = resolve_choice(&dir.path().join("New"));

        // Assert
        assert_eq!(busy, games.join(SUBFOLDER));
        assert_eq!(fresh, empty);
        assert_eq!(missing, dir.path().join("New"));
    }

    #[test]
    fn a_picked_drive_root_gets_an_xlqy_subfolder() {
        // Arrange
        let root = if cfg!(windows) { PathBuf::from("D:\\") } else { PathBuf::from("/") };

        // Act
        let resolved = resolve_choice(&root);

        // Assert
        assert_eq!(resolved, root.join(SUBFOLDER));
    }

    #[test]
    fn within_compares_whole_components() {
        // Arrange
        let dir = Path::new("/data/XLQY");

        // Act
        let cases = [is_within(Path::new("/data/XLQY/game"), dir), is_within(Path::new("/data/XLQY2"), dir)];

        // Assert
        assert_eq!(cases, [true, false]);
    }
}
