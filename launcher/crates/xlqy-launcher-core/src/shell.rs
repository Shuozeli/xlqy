//! Desktop integration for setup / uninstall (design §4.2 step 4, §4.8).
//!
//! * macOS: the installed `.app` in `~/Applications` is the shortcut
//!   (Launchpad / Spotlight index it); nothing else to create.
//! * Windows: Start-menu and desktop `.lnk` files, written in-process
//!   through the shell's `IShellLinkW` COM object (no child process). If
//!   that fails, PowerShell's `WScript.Shell` is tried (paths passed in
//!   environment variables, never in a command line). A shortcut that still
//!   cannot be made is reported, not fatal: Setup goes on without it,
//!   because a missing shortcut must never stop the install. And the per-user
//!   uninstall entry `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\XLQY`
//!   ("应用和功能" lists it; it runs `"XLQY Launcher.exe" --uninstall`).

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::paths::InstallPaths;

pub const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\XLQY";
pub const DISPLAY_NAME: &str = "仙侣奇缘2";

/// The `HKCU` uninstall key of `paths`: [`UNINSTALL_KEY`] for the real
/// per-user install only. A test install moved by `XLQY_INSTALL_BASE` gets
/// its own `XLQY-test-<hash of its app dir>` key, so setup and uninstall
/// there never overwrite or delete the real entry.
pub fn uninstall_key(paths: &InstallPaths) -> String {
    if *paths == InstallPaths::defaults() {
        return UNINSTALL_KEY.to_owned();
    }
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(paths.app_dir.to_string_lossy().as_bytes());
    format!("{UNINSTALL_KEY}-test-{}", hex::encode(&digest[..8]))
}

/// One attempt per shortcut (Start menu, desktop): the `.lnk` written, or
/// why it could not be. Callers keep the successes and log the failures.
#[cfg(not(windows))]
pub fn create_shortcuts(_paths: &InstallPaths) -> Vec<Result<PathBuf>> {
    Vec::new()
}

/// The icon inside the launcher may be another one after a self-update, at the
/// same path. Explorer keeps pictures by path: tell it to read them again.
#[cfg(not(windows))]
pub fn refresh_icons() {}

#[cfg(not(windows))]
pub fn register_uninstall(_paths: &InstallPaths, _version: &str) -> Result<bool> {
    Ok(false)
}

#[cfg(not(windows))]
pub fn unregister_uninstall(_paths: &InstallPaths) -> Result<()> {
    Ok(())
}

#[cfg(not(windows))]
pub fn delete_after_exit(file: &Path, _dir: &Path) -> Result<()> {
    crate::fsutil::remove_tree(file)
}

/// Native dialog titled `title` (Windows); elsewhere the text goes to
/// stderr. With `ask`, returns whether the user chose "是"; otherwise true.
#[cfg(not(windows))]
pub fn message_box(_title: &str, text: &str, _ask: bool) -> bool {
    eprintln!("{text}");
    true
}

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use anyhow::{bail, Context};
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    pub fn message_box(title: &str, text: &str, ask: bool) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MessageBoxW, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND, MB_YESNO,
        };
        let style = if ask { MB_YESNO | MB_ICONQUESTION } else { MB_OK | MB_ICONINFORMATION };
        let (text, title) = (wide(text), wide(title));
        let rc = unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), style | MB_SETFOREGROUND) };
        !ask || rc == IDYES
    }

    // ASCII-only script; every value arrives through the environment.
    const LNK_SCRIPT: &str = "$ErrorActionPreference='Stop';\
        [Console]::OutputEncoding=[Text.Encoding]::UTF8;\
        $d=$env:XLQY_LNK_DIR; if(-not $d){$d=[Environment]::GetFolderPath($env:XLQY_LNK_KIND)};\
        New-Item -ItemType Directory -Force -Path $d | Out-Null;\
        $p=Join-Path $d $env:XLQY_LNK_NAME;\
        $s=(New-Object -ComObject WScript.Shell).CreateShortcut($p);\
        $s.TargetPath=$env:XLQY_LNK_TARGET; $s.WorkingDirectory=$env:XLQY_LNK_CWD;\
        $s.IconLocation=$env:XLQY_LNK_TARGET+',0'; $s.Description=$env:XLQY_LNK_DESC; $s.Save();\
        [Console]::Out.Write($p)";

    const LNK_DESC: &str = "仙侣奇缘2 启动器";

    /// Fallback only: the PowerShell route the launcher used up to build 3.
    fn shortcut_powershell(dir: Option<&Path>, kind: &str, paths: &InstallPaths) -> Result<PathBuf> {
        let target = paths.installed_exe();
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", LNK_SCRIPT])
            .env("XLQY_LNK_DIR", dir.map(|d| d.as_os_str().to_owned()).unwrap_or_default())
            .env("XLQY_LNK_KIND", kind)
            .env("XLQY_LNK_NAME", crate::paths::SHORTCUT_NAME)
            .env("XLQY_LNK_TARGET", &target)
            .env("XLQY_LNK_CWD", &paths.app_dir)
            .env("XLQY_LNK_DESC", LNK_DESC)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .context("run powershell to create a shortcut")?;
        if !out.status.success() {
            bail!("powershell exited with {}: {}", out.status, String::from_utf8_lossy(&out.stderr).trim());
        }
        Ok(PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
    }

    /// The per-user Start-menu `Programs` folder or the desktop (which may
    /// be redirected, e.g. to OneDrive), as the shell reports it.
    fn known_folder(kind: &str) -> Result<PathBuf> {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{SHGetKnownFolderPath, FOLDERID_Desktop, FOLDERID_Programs, KF_FLAG_DEFAULT};
        let id = if kind == "Programs" { &FOLDERID_Programs } else { &FOLDERID_Desktop };
        unsafe {
            let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).with_context(|| format!("SHGetKnownFolderPath {kind}"))?;
            let s = p.to_string();
            CoTaskMemFree(Some(p.0 as *const _));
            Ok(PathBuf::from(s.with_context(|| format!("{kind} folder path is not UTF-16"))?))
        }
    }

    /// Writes `lnk` in-process with `IShellLinkW` + `IPersistFile`.
    pub(crate) fn write_lnk(lnk: &Path, target: &Path, cwd: &Path, desc: &str) -> Result<()> {
        use windows::core::{Interface, HSTRING};
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        };
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        unsafe {
            // S_OK / S_FALSE: this call owns one CoUninitialize. Changed mode
            // (COM already set up as MTA on this thread) still works for an
            // in-process shell link, and must not be balanced.
            let owned = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let result = (|| -> windows::core::Result<()> {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(&HSTRING::from(target))?;
                link.SetWorkingDirectory(&HSTRING::from(cwd))?;
                link.SetIconLocation(&HSTRING::from(target), 0)?;
                link.SetDescription(&HSTRING::from(desc))?;
                link.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk), true)
            })();
            if owned {
                CoUninitialize();
            }
            result.with_context(|| format!("IShellLinkW save {}", lnk.display()))
        }
    }

    fn shortcut_native(dir: Option<&Path>, kind: &str, paths: &InstallPaths) -> Result<PathBuf> {
        let dir = match dir {
            Some(d) => d.to_path_buf(),
            None => known_folder(kind)?,
        };
        std::fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
        let lnk = dir.join(crate::paths::SHORTCUT_NAME);
        write_lnk(&lnk, &paths.installed_exe(), &paths.app_dir, LNK_DESC)?;
        Ok(lnk)
    }

    fn shortcut(dir: Option<&Path>, kind: &str, paths: &InstallPaths) -> Result<PathBuf> {
        match shortcut_native(dir, kind, paths) {
            Ok(p) => Ok(p),
            Err(native) => shortcut_powershell(dir, kind, paths)
                .map_err(|ps| anyhow::anyhow!("create {kind} shortcut: {native:#}; powershell fallback: {ps:#}")),
        }
    }

    pub fn create_shortcuts(paths: &InstallPaths) -> Vec<Result<PathBuf>> {
        vec![
            shortcut(paths.start_menu.as_deref(), "Programs", paths),
            shortcut(paths.desktop.as_deref(), "Desktop", paths),
        ]
    }

    pub fn refresh_icons() {
        use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            unsafe { RegCloseKey(self.0) };
        }
    }

    impl Key {
        fn set_str(&self, name: &str, value: &str) -> Result<()> {
            let v = wide(value);
            let rc = unsafe {
                RegSetValueExW(self.0, wide(name).as_ptr(), 0, REG_SZ, v.as_ptr().cast(), (v.len() * 2) as u32)
            };
            if rc != ERROR_SUCCESS {
                bail!("RegSetValueExW {name}: {rc}");
            }
            Ok(())
        }
        fn set_dword(&self, name: &str, value: u32) -> Result<()> {
            let rc = unsafe {
                RegSetValueExW(self.0, wide(name).as_ptr(), 0, REG_DWORD, (&value as *const u32).cast(), 4)
            };
            if rc != ERROR_SUCCESS {
                bail!("RegSetValueExW {name}: {rc}");
            }
            Ok(())
        }
    }

    pub fn register_uninstall(paths: &InstallPaths, version: &str) -> Result<bool> {
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(&uninstall_key(paths)).as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                std::ptr::null(),
                &mut hkey,
                std::ptr::null_mut(),
            )
        };
        if rc != ERROR_SUCCESS {
            bail!("RegCreateKeyExW: {rc}");
        }
        let key = Key(hkey);
        let exe = paths.installed_exe().display().to_string();
        let size_kb = std::fs::metadata(&exe).map(|m| m.len() / 1024).unwrap_or(0) as u32;
        key.set_str("DisplayName", DISPLAY_NAME)?;
        key.set_str("DisplayVersion", version)?;
        key.set_str("Publisher", "XLQY")?;
        key.set_str("InstallLocation", &paths.app_dir.display().to_string())?;
        key.set_str("DisplayIcon", &format!("{exe},0"))?;
        key.set_str("UninstallString", &format!("\"{exe}\" --uninstall"))?;
        key.set_str("QuietUninstallString", &format!("\"{exe}\" --uninstall --quiet"))?;
        key.set_dword("NoModify", 1)?;
        key.set_dword("NoRepair", 1)?;
        key.set_dword("EstimatedSize", size_kb)?;
        Ok(true)
    }

    pub fn unregister_uninstall(paths: &InstallPaths) -> Result<()> {
        let rc = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&uninstall_key(paths)).as_ptr()) };
        // 2 = ERROR_FILE_NOT_FOUND: nothing registered.
        if rc != ERROR_SUCCESS && rc != 2 {
            bail!("RegDeleteTreeW: {rc}");
        }
        Ok(())
    }

    /// The running exe cannot delete itself: a hidden `cmd` waits ~2 s for
    /// this process to exit, then removes the exe and its directory.
    pub fn delete_after_exit(file: &Path, dir: &Path) -> Result<()> {
        let line = format!(
            "/d /c ping -n 3 127.0.0.1 >nul & del /f /q \"{}\" & rmdir /s /q \"{}\"",
            file.display(),
            dir.display()
        );
        Command::new("cmd.exe")
            .raw_arg(line)
            .current_dir(std::env::temp_dir())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("schedule launcher removal")?;
        Ok(())
    }
}

#[cfg(test)]
mod key_tests {
    use super::*;

    #[test]
    fn a_test_install_base_never_uses_the_real_uninstall_key() {
        // Arrange
        let base = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();

        // Act
        let keys = [base.path(), other.path()].map(|dir| uninstall_key(&InstallPaths::under(dir)));

        // Assert
        for key in &keys {
            assert_ne!(key, UNINSTALL_KEY);
            assert!(key.starts_with(&format!("{UNINSTALL_KEY}-test-")), "{key}");
        }
        assert_ne!(keys[0], keys[1], "each test base has its own key");
    }

    #[test]
    fn the_real_install_uses_the_default_uninstall_key() {
        // Arrange
        let paths = InstallPaths::defaults();

        // Act
        let key = uninstall_key(&paths);

        // Assert
        assert_eq!(key, UNINSTALL_KEY);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::win::write_lnk;

    #[test]
    fn native_lnk_is_written_without_powershell_for_a_non_ascii_path() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("开始菜单");
        std::fs::create_dir_all(&folder).unwrap();
        let target = std::env::current_exe().unwrap();
        let lnk = folder.join("仙侣奇缘2.lnk");

        // Act
        write_lnk(&lnk, &target, dir.path(), "仙侣奇缘2 启动器").unwrap();

        // Assert: MS-SHLLINK header size 0x4C and the shell-link CLSID.
        let bytes = std::fs::read(&lnk).unwrap();
        assert_eq!(&bytes[..4], &[0x4C, 0, 0, 0]);
        assert_eq!(&bytes[4..8], &[0x01, 0x14, 0x02, 0x00]);
    }
}
