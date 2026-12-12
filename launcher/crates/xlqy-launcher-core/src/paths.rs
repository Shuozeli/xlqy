//! Per-user install locations of the launcher itself and its data
//! (design §1.3, §4.2). No administrator rights anywhere.
//!
//! | | macOS arm64 | Windows x64 |
//! | --- | --- | --- |
//! | installed launcher | `~/Applications/XLQY Launcher.app` | `%LOCALAPPDATA%\Programs\XLQY\XLQY Launcher.exe` |
//! | data dir | `~/Library/Application Support/XLQY Games` | `%LOCALAPPDATA%\XLQY` |
//! | launcher root (self-update `Layout`) | `<data>/launcher` | `<data>\launcher` |
//! | game root | `<data>/xlqy` | `<data>\game` |
//! | shortcuts | the `.app` itself | Start menu + desktop `.lnk`, HKCU uninstall key |
//!
//! The game root is only the default: the player chooses it at install time
//! and can move it later (`settings.txt` `install_dir`, [`crate::location`],
//! [`crate::relocate`]).
//!
//! Saves are Electron `userData` ([`InstallPaths::game_user_data`]:
//! `~/Library/Application Support/XLQY`, `%APPDATA%\XLQY`), outside all of
//! these and never inside the game root, so moving the game never moves
//! them; uninstall keeps them unless the player asks to delete them.
//!
//! `XLQY_INSTALL_BASE=<dir>` (tests) moves everything under `<dir>`:
//! `Applications/`, `Data/`, `StartMenu/`, `Desktop/`, `UserData/`.

use std::path::{Path, PathBuf};

pub const OVERRIDE_ENV: &str = "XLQY_INSTALL_BASE";

/// Name of the installed launcher (bundle or exe) and of the single
/// top-level entry of a `launcher` product manifest.
pub const LAUNCHER_APP: &str = if cfg!(windows) {
    "XLQY Launcher.exe"
} else {
    "XLQY Launcher.app"
};

/// Executable inside [`LAUNCHER_APP`] (manifest `launch.executable`).
pub const LAUNCHER_EXE_REL: &str = if cfg!(windows) {
    "XLQY Launcher.exe"
} else {
    "XLQY Launcher.app/Contents/MacOS/xlqy-launcher"
};

/// Shortcut file name (Windows).
pub const SHORTCUT_NAME: &str = "仙侣奇缘2 启动器.lnk";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallPaths {
    /// Directory holding [`LAUNCHER_APP`].
    pub app_dir: PathBuf,
    pub data_dir: PathBuf,
    /// Windows shortcut folders; `None` = the user's real Start menu
    /// "Programs" / Desktop (resolved by the shell, OneDrive-safe).
    pub start_menu: Option<PathBuf>,
    pub desktop: Option<PathBuf>,
    /// The game's Electron `userData` (saves, game log, caches).
    pub game_user_data: PathBuf,
}

fn env_dir(name: &str, fallback: &str) -> PathBuf {
    std::env::var_os(name)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(fallback))
}

impl InstallPaths {
    /// Defaults for this user, or everything under `XLQY_INSTALL_BASE`.
    pub fn detect() -> Self {
        match std::env::var_os(OVERRIDE_ENV).filter(|v| !v.is_empty()) {
            Some(base) => Self::under(Path::new(&base)),
            None => Self::defaults(),
        }
    }

    pub fn under(base: &Path) -> Self {
        Self {
            app_dir: base.join("Applications"),
            data_dir: base.join("Data"),
            start_menu: Some(base.join("StartMenu")),
            desktop: Some(base.join("Desktop")),
            game_user_data: base.join("UserData"),
        }
    }

    pub fn defaults() -> Self {
        if cfg!(windows) {
            let local = env_dir("LOCALAPPDATA", "C:\\XLQY");
            let roaming = env_dir("APPDATA", "C:\\XLQY");
            Self {
                app_dir: local.join("Programs").join("XLQY"),
                data_dir: local.join("XLQY"),
                start_menu: None,
                desktop: None,
                game_user_data: roaming.join("XLQY"),
            }
        } else {
            let home = env_dir("HOME", "/tmp");
            Self {
                app_dir: home.join("Applications"),
                data_dir: home.join("Library/Application Support/XLQY Games"),
                start_menu: None,
                desktop: None,
                game_user_data: home.join("Library/Application Support/XLQY"),
            }
        }
    }

    pub fn launcher_root(&self) -> PathBuf {
        self.data_dir.join("launcher")
    }

    pub fn game_root(&self) -> PathBuf {
        self.data_dir.join(if cfg!(windows) { "game" } else { "xlqy" })
    }

    pub fn settings_file(&self) -> PathBuf {
        self.launcher_root().join("settings.txt")
    }

    /// Shortcuts created by setup, one path per line (removed on uninstall).
    pub fn shortcuts_file(&self) -> PathBuf {
        self.launcher_root().join("shortcuts.txt")
    }

    /// Open move of the game folder (移动游戏目录, [`crate::relocate`]).
    pub fn move_journal(&self) -> PathBuf {
        crate::relocate::journal_path(&self.settings_file())
    }

    /// Folders a game root must never be put inside: the installed
    /// launcher (Windows: all of `Programs\XLQY`, which uninstall removes)
    /// and the launcher's own data.
    pub fn launcher_owned(&self) -> Vec<PathBuf> {
        let app = if cfg!(windows) { self.app_dir.clone() } else { self.installed_launcher() };
        vec![app, self.launcher_root()]
    }

    pub fn installed_launcher(&self) -> PathBuf {
        self.app_dir.join(LAUNCHER_APP)
    }

    pub fn installed_exe(&self) -> PathBuf {
        self.app_dir.join(LAUNCHER_EXE_REL)
    }

    /// Is `exe` the installed launcher (as opposed to a downloaded Setup)?
    pub fn is_installed_exe(&self, exe: &Path) -> bool {
        match (exe.canonicalize(), self.installed_exe().canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_base_keeps_everything_inside() {
        // Arrange
        let base = Path::new("/x/base");

        // Act
        let p = InstallPaths::under(base);

        // Assert
        for path in [p.installed_exe(), p.launcher_root(), p.game_root(), p.settings_file()] {
            assert!(path.starts_with(base), "{}", path.display());
        }
        assert_ne!(p.launcher_root(), p.game_root());
    }

    #[test]
    fn game_root_default_matches_settings_default() {
        // Arrange
        let p = InstallPaths::defaults();

        // Act
        let game = p.game_root();

        // Assert
        assert_eq!(game, crate::settings::default_install_dir());
    }

    #[test]
    fn missing_installed_exe_is_not_this_exe() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let p = InstallPaths::under(dir.path());
        let me = std::env::current_exe().unwrap();

        // Act
        let installed = p.is_installed_exe(&me);

        // Assert
        assert!(!installed);
    }
}
