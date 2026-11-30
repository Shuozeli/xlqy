//! WebView2 pre-flight (design §4.1 Phase 0 finding): a bare Tauri exe
//! without the WebView2 runtime shows an English "Error" box and never
//! exits, so the launcher checks *before creating any window* and handles a
//! missing runtime with a native dialog in the launcher language (the saved
//! setting, else the system language; `i18n::installed_locale`).
//!
//! Detection mirrors Tauri's NSIS script: the `pv` value of the Evergreen
//! runtime client key under HKLM (WOW6432Node and native) or HKCU. If
//! `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` is set (fixed-version runtime, also
//! how Phase 0 simulated absence), that folder must hold
//! `msedgewebview2.exe`. Non-Windows platforms always report present.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Present(String),
    Missing(String),
}

pub const MISSING_TITLE_ZH: &str = "仙侣奇缘2 启动器";
pub const MISSING_ZH: &str = "启动器需要 Microsoft Edge WebView2 运行时才能显示界面，但这台电脑上没有找到它。\n\n点击“是”从微软官方网站下载并安装（约 2 MB，需要联网），安装完成后启动器会自动继续。\n点击“否”退出。";
pub const INSTALL_FAILED_ZH: &str = "WebView2 运行时安装失败。请稍后重试，或手动访问 https://go.microsoft.com/fwlink/p/?LinkId=2124703 下载安装后再打开启动器。";
pub const BOOTSTRAPPER_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
/// Exit code when the runtime is missing and was not installed.
pub const EXIT_MISSING: i32 = 3;

pub fn detect() -> Status {
    if let Some(folder) = std::env::var_os("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER") {
        let exe = std::path::Path::new(&folder).join("msedgewebview2.exe");
        return if exe.is_file() {
            Status::Present(format!("fixed:{}", exe.display()))
        } else {
            Status::Missing(format!("{} not found", exe.display()))
        };
    }
    detect_installed()
}

#[cfg(not(windows))]
fn detect_installed() -> Status {
    Status::Present("system webview".into())
}

#[cfg(windows)]
fn detect_installed() -> Status {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    const CLIENT: &str = "Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    let keys = [
        (HKEY_LOCAL_MACHINE, format!("SOFTWARE\\WOW6432Node\\{CLIENT}")),
        (HKEY_LOCAL_MACHINE, format!("SOFTWARE\\{CLIENT}")),
        (HKEY_CURRENT_USER, format!("Software\\{CLIENT}")),
    ];
    for (hive, key) in keys {
        if let Some(pv) = reg_string(hive, &key, "pv") {
            if !pv.is_empty() && pv != "0.0.0.0" {
                return Status::Present(pv);
            }
        }
    }
    Status::Missing("WebView2 runtime registry keys not found".into())
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[cfg(windows)]
pub(crate) fn reg_string(
    hive: windows_sys::Win32::System::Registry::HKEY,
    key: &str,
    value: &str,
) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_SZ};
    let (key, value) = (wide(key), wide(value));
    let mut buf = [0u16; 128];
    let mut len = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            hive,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if rc != 0 {
        return None;
    }
    let chars = (len as usize / 2).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..chars]))
}

/// Native message box; returns true for "是" (Yes).
#[cfg(windows)]
pub fn ask_yes_no(title: &str, text: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONWARNING, MB_SETFOREGROUND, MB_YESNO,
    };
    let (text, title) = (wide(text), wide(title));
    let rc = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND,
        )
    };
    rc == IDYES
}

#[cfg(windows)]
pub fn show_error(title: &str, text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let (text, title) = (wide(text), wide(title));
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

/// Download Microsoft's Evergreen bootstrapper and run it silently.
#[cfg(windows)]
fn install_runtime() -> anyhow::Result<()> {
    use crate::transport::{DefaultTransport, Transport};
    let dir = std::env::temp_dir().join("xlqy-webview2");
    std::fs::create_dir_all(&dir)?;
    let exe = dir.join("MicrosoftEdgeWebview2Setup.exe");
    let bytes = DefaultTransport::new().get(BOOTSTRAPPER_URL, 16 * 1024 * 1024)?;
    std::fs::write(&exe, bytes)?;
    let status = std::process::Command::new(&exe)
        .args(["/silent", "/install"])
        .status()?;
    anyhow::ensure!(status.success(), "bootstrapper exited with {status}");
    Ok(())
}

/// Call before building any window. `Ok(())` means the UI can start;
/// `Err(code)` means exit with that code (the user was told in Chinese, or
/// with `interactive == false` the message is printed instead).
pub fn ensure_before_window(interactive: bool) -> Result<(), i32> {
    let reason = match detect() {
        Status::Present(_) => return Ok(()),
        Status::Missing(reason) => reason,
    };
    let locale = crate::i18n::installed_locale();
    if !interactive {
        eprintln!("{}", missing_details(&locale, &reason));
        return Err(EXIT_MISSING);
    }
    #[cfg(windows)]
    {
        let title = crate::i18n::t(&locale, MISSING_TITLE_ZH);
        if !ask_yes_no(title, crate::i18n::t(&locale, MISSING_ZH)) {
            return Err(EXIT_MISSING);
        }
        let result = install_runtime();
        if let Err(e) = &result {
            crate::logfile::write(&format!("webview2: runtime install failed: {e:#}"));
        }
        let installed = result.is_ok() && matches!(detect(), Status::Present(_));
        if installed {
            return Ok(());
        }
        let text = format!(
            "{}\n\n{}",
            crate::i18n::t(&locale, INSTALL_FAILED_ZH),
            crate::i18n::log_file_line(&locale)
        );
        show_error(title, &text);
    }
    Err(EXIT_MISSING)
}

/// The "runtime missing" text with its detail line, in `locale` (the
/// Chinese output is unchanged: `{MISSING_ZH}\n（详情：{reason}）`).
fn missing_details(locale: &str, reason: &str) -> String {
    crate::i18n::t(locale, "{MISSING_ZH}\n（详情：{reason}）")
        .replace("{MISSING_ZH}", crate::i18n::t(locale, MISSING_ZH))
        .replace("{reason}", reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_runtime_folder_without_exe_is_missing() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", dir.path());

        // Act
        let status = detect();
        let gate = ensure_before_window(false);
        std::env::remove_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER");

        // Assert
        assert!(matches!(status, Status::Missing(_)));
        assert_eq!(gate, Err(EXIT_MISSING));
    }

    #[test]
    fn missing_runtime_dialogs_are_english_for_english_players() {
        // Arrange
        let texts = [MISSING_TITLE_ZH, MISSING_ZH, INSTALL_FAILED_ZH];

        // Act
        let english: Vec<&str> = texts.iter().map(|text| crate::i18n::t("en", text)).collect();
        let details = missing_details("en", "registry keys not found");

        // Assert
        for (source, text) in texts.iter().zip(&english) {
            assert!(text.is_ascii() && text != source, "{text}");
        }
        assert!(!english[2].contains("]("), "no markdown link: {}", english[2]);
        assert!(details.is_ascii() && details.ends_with("registry keys not found)"), "{details}");
    }

    #[test]
    fn missing_runtime_details_keep_the_chinese_text() {
        // Arrange
        let reason = "WebView2 runtime registry keys not found";

        // Act
        let details = missing_details("zh", reason);

        // Assert
        assert_eq!(details, format!("{MISSING_ZH}\n（详情：{reason}）"));
    }
}
