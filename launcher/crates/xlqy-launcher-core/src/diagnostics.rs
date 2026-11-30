//! 查看日志 / 复制日志 (design §4.3): a plain-text support report a player
//! can paste into a QQ group. A diagnostic header (launcher, game, channel,
//! OS, CPU, install location, mirrors, log files) and the tail of the
//! launcher log and of the game (Electron) log, newest last.
//!
//! Safe to paste: the user's home directory becomes `~` (macOS) or
//! `%USERPROFILE%` (Windows), and anything that looks like a credential
//! (`token=`, `key=`, `signature=`, `Authorization`, bearer tokens, long
//! mixed-case base64 runs, 96+ hex digits such as an Ed25519 signature) is
//! replaced by `<redacted>`. SHA-256 digests (64 hex) stay: they are public
//! content ids and help support. The launcher holds no secrets anyway
//! ([`crate::logfile`]); this is a second line of defence.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Lines of each log shown and copied.
pub const TAIL_LINES: usize = 500;
/// Bytes read from the end of a log file to find [`TAIL_LINES`] lines.
const TAIL_BYTES: u64 = 512 * 1024;

#[derive(Clone, Debug, Default)]
pub struct Info {
    pub launcher_version: String,
    pub launcher_build_seq: u64,
    /// `(version, build_seq)` of the installed game.
    pub game: Option<(String, u64)>,
    pub channel: String,
    pub os: String,
    pub arch: String,
    pub install_dir: PathBuf,
    pub primary_mirrors: Vec<String>,
    pub backup_mirrors: Vec<String>,
    pub launcher_log: PathBuf,
    pub game_log: Option<PathBuf>,
    /// The message on screen when it is an error.
    pub last_error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

/// One redacted log line with its highlight level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub level: Level,
    pub text: String,
}

/// What the 查看日志 panel shows; [`Report::text`] is what 复制日志 copies.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub header: String,
    /// `(section title, lines)`: the launcher log, then the game log.
    pub sections: Vec<(String, Vec<Line>)>,
}

impl Report {
    pub fn text(&self) -> String {
        let mut out = self.header.clone();
        for (title, lines) in &self.sections {
            out.push_str(&format!("\n---- {title} ----\n"));
            for l in lines {
                out.push_str(&l.text);
                out.push('\n');
            }
        }
        out
    }
}

/// [`Info`] for the launcher `settings` (install location, channel,
/// mirrors), this machine and the log files. Local only, never fails.
pub fn collect(settings: &crate::settings::Settings, launcher_version: String, last_error: Option<String>) -> Info {
    let layout = crate::layout::Layout::new(&settings.install_dir);
    let game = crate::ops::status(&layout)
        .ok()
        .and_then(|st| st.current)
        .map(|c| (c.version, c.build_seq));
    let builtin = crate::mirrors::builtin_backups(&settings.base_urls);
    let remembered = crate::ops::remembered_backups(&layout);
    let tiers = crate::mirrors::Tiers::build(
        &settings.base_urls,
        &crate::ops::remembered_mirrors(&layout),
        builtin.iter().chain(&remembered),
    );
    Info {
        launcher_version,
        launcher_build_seq: crate::roots::LAUNCHER_BUILD_SEQ,
        game,
        channel: settings.channel.clone(),
        os: os_description(),
        arch: arch_description(),
        install_dir: settings.install_dir.clone(),
        primary_mirrors: tiers.primary,
        backup_mirrors: tiers.backup,
        launcher_log: crate::logfile::log_file(),
        game_log: game_log_file(),
        last_error,
    }
}

/// Build the report: header from `info`, log tails from disk, everything
/// redacted with `redactor`.
pub fn build(info: &Info, redactor: &Redactor) -> Report {
    let r = |s: &str| redactor.redact(s);
    let mut h = String::from("XLQY launcher diagnostics\n");
    h.push_str(&format!("time: {}\n", crate::logfile::utc(crate::now_unix())));
    h.push_str(&format!("launcher: {} (build {})\n", info.launcher_version, info.launcher_build_seq));
    match &info.game {
        Some((v, seq)) => h.push_str(&format!("game: {v} (build {seq})\n")),
        None => h.push_str("game: not installed\n"),
    }
    h.push_str(&format!("channel: {}\n", r(&info.channel)));
    h.push_str(&format!("os: {}\n", r(&info.os)));
    h.push_str(&format!("arch: {}\n", info.arch));
    h.push_str(&format!("install_dir: {}\n", r(&info.install_dir.display().to_string())));
    h.push_str(&format!("mirrors (primary): {}\n", r(&info.primary_mirrors.join(" "))));
    let backups = if info.backup_mirrors.is_empty() { "none".to_string() } else { info.backup_mirrors.join(" ") };
    h.push_str(&format!("mirrors (backup): {}\n", r(&backups)));
    h.push_str(&format!("launcher_log: {}\n", r(&info.launcher_log.display().to_string())));
    match &info.game_log {
        Some(p) => h.push_str(&format!("game_log: {}\n", r(&p.display().to_string()))),
        None => h.push_str("game_log: none\n"),
    }
    if let Some(e) = &info.last_error {
        h.push_str(&format!("last_error: {}\n", r(&e.replace(['\r', '\n'], " "))));
    }
    let mut sections = Vec::new();
    let launcher = tail_lines(&info.launcher_log, TAIL_LINES);
    sections.push((
        format!("launcher log (last {} lines, newest last)", launcher.len()),
        launcher.iter().map(|l| classify(&r(l))).collect(),
    ));
    if let Some(p) = &info.game_log {
        let game = tail_lines(p, TAIL_LINES);
        sections.push((
            format!("game log (last {} lines, newest last)", game.len()),
            game.iter().map(|l| classify(&r(l))).collect(),
        ));
    }
    Report { header: h, sections }
}

/// Highlight level of a log line.
pub fn classify(text: &str) -> Line {
    let lower = text.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w) || text.contains(w));
    let level = if has(&["failed", "error", "panic", "fatal", "失败", "错误", "rejected", "mismatch"]) {
        Level::Error
    } else if has(&["warn", "retry", "attempt ", "cools down", "skipping", "backup mirror", "timeout", "重试", "not used", "ignored"]) {
        Level::Warn
    } else {
        Level::Info
    };
    Line { level, text: text.to_string() }
}

/// The last `n` lines of `path` (and of `<path>.1` when the current file
/// is shorter, i.e. right after a rotation); empty when unreadable.
pub fn tail_lines(path: &Path, n: usize) -> Vec<String> {
    let mut lines = read_tail(path, n);
    if lines.len() < n {
        let rotated = PathBuf::from(format!("{}.1", path.display()));
        let mut older = read_tail(&rotated, n - lines.len());
        older.append(&mut lines);
        lines = older;
    }
    lines
}

fn read_tail(path: &Path, n: usize) -> Vec<String> {
    let Ok(mut file) = fs::File::open(path) else {
        return Vec::new();
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(TAIL_BYTES);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut all: Vec<&str> = text.lines().collect();
    if start > 0 && !all.is_empty() {
        all.remove(0); // a partial first line
    }
    let skip = all.len().saturating_sub(n);
    all[skip..].iter().map(|l| l.trim_end_matches('\r').to_string()).collect()
}

/// Replaces the home directory and credential-like values.
#[derive(Clone, Debug, Default)]
pub struct Redactor {
    /// `(path, replacement)`, longest first.
    homes: Vec<(String, String)>,
    case_insensitive: bool,
}

impl Redactor {
    /// For this user: `HOME` -> `~`; on Windows `USERPROFILE` ->
    /// `%USERPROFILE%` (both slash styles, any letter case).
    pub fn for_user() -> Self {
        if cfg!(windows) {
            let home = std::env::var("USERPROFILE").unwrap_or_default();
            Self::new(&home, "%USERPROFILE%", true)
        } else {
            let home = std::env::var("HOME").unwrap_or_default();
            Self::new(&home, "~", false)
        }
    }

    pub fn new(home: &str, replacement: &str, case_insensitive: bool) -> Self {
        let home = home.trim_end_matches(['/', '\\']);
        let mut homes = Vec::new();
        // A bare "/" or "C:" would replace too much.
        if home.chars().filter(|c| *c == '/' || *c == '\\').count() >= 1 && home.len() > 3 {
            homes.push((home.to_string(), replacement.to_string()));
            let fwd = home.replace('\\', "/");
            if fwd != home {
                homes.push((fwd, replacement.to_string()));
            }
            let back = home.replace('/', "\\");
            if back != home {
                homes.push((back, replacement.to_string()));
            }
        }
        homes.sort_by_key(|(h, _)| std::cmp::Reverse(h.len()));
        Self { homes, case_insensitive }
    }

    pub fn redact(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (home, with) in &self.homes {
            out = replace_all(&out, home, with, self.case_insensitive);
        }
        redact_secrets(&out)
    }
}

/// `hay` with every `needle` replaced (ASCII case folding when `ci`).
fn replace_all(hay: &str, needle: &str, with: &str, ci: bool) -> String {
    if needle.is_empty() {
        return hay.to_string();
    }
    let (h, n) = (hay.as_bytes(), needle.as_bytes());
    let mut out = String::with_capacity(hay.len());
    let mut i = 0;
    let mut copied = 0;
    while i + n.len() <= h.len() {
        let window = &h[i..i + n.len()];
        let hit = if ci { window.eq_ignore_ascii_case(n) } else { window == n };
        if hit && hay.is_char_boundary(i) && hay.is_char_boundary(i + n.len()) {
            out.push_str(&hay[copied..i]);
            out.push_str(with);
            i += n.len();
            copied = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&hay[copied..]);
    out
}

const SECRET_NAMES: &[&str] = &[
    "token", "access_token", "refresh_token", "key", "api_key", "apikey", "api-key", "x-api-key",
    "secret", "client_secret", "password", "passwd", "pwd", "sig", "signature", "auth",
    "authorization", "credential", "credentials", "session", "cookie",
];

fn is_secret_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SECRET_NAMES.contains(&lower.as_str())
        || ["token", "secret", "password", "signature", "apikey", "api_key"].iter().any(|s| lower.ends_with(s))
}

/// End of a value starting at `from`; `query` values (`name=value`) also
/// end at `:` (`?token=x: 276 bytes`).
fn value_end(bytes: &[u8], from: usize, query: bool) -> usize {
    let mut j = from;
    while j < bytes.len()
        && !matches!(bytes[j], b' ' | b'\t' | b'&' | b'"' | b'\'' | b',' | b';' | b')' | b'>')
        && !(query && bytes[j] == b':')
    {
        j += 1;
    }
    j
}

/// Credential-looking values -> `<redacted>`.
pub fn redact_secrets(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut copied = 0;
    while i < b.len() {
        // name=value / name: value
        if b[i] == b'=' || (b[i] == b':' && b.get(i + 1) == Some(&b' ')) {
            let mut s = i;
            while s > 0 && (b[s - 1].is_ascii_alphanumeric() || b[s - 1] == b'_' || b[s - 1] == b'-') {
                s -= 1;
            }
            if s < i && is_secret_name(&text[s..i]) {
                let mut v = i + 1;
                while v < b.len() && b[v] == b' ' {
                    v += 1;
                }
                // `Authorization: Bearer xyz`: the scheme and the token.
                let query = b[i] == b'=';
                let mut end = value_end(b, v, query);
                if text[v..end].eq_ignore_ascii_case("bearer") || text[v..end].eq_ignore_ascii_case("basic") {
                    end = value_end(b, (end + 1).min(b.len()), query);
                }
                if end > v {
                    out.push_str(&text[copied..v]);
                    out.push_str("<redacted>");
                    copied = end;
                    i = end;
                    continue;
                }
            }
        }
        // Long tokens: 96+ hex digits, or 40+ base64-ish characters mixing
        // upper case, lower case and digits.
        if is_token_byte(b[i]) && (i == 0 || !is_token_byte(b[i - 1])) {
            let mut j = i;
            while j < b.len() && is_token_byte(b[j]) {
                j += 1;
            }
            let run = &text[i..j];
            let hex = run.len() >= 96 && run.bytes().all(|c| c.is_ascii_hexdigit());
            let b64 = run.len() >= 40
                && run.bytes().any(|c| c.is_ascii_uppercase())
                && run.bytes().any(|c| c.is_ascii_lowercase())
                && run.bytes().any(|c| c.is_ascii_digit());
            if hex || b64 {
                out.push_str(&text[copied..i]);
                out.push_str("<redacted>");
                copied = j;
                i = j;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&text[copied..]);
    out
}

fn is_token_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'+' | b'=' | b'_' | b'-')
}

/// Operating system name and version, e.g. `macOS 15.1 (24B83)` or
/// `Windows 11 Pro 23H2 (build 22631)`.
pub fn os_description() -> String {
    os_impl()
}

#[cfg(target_os = "macos")]
fn os_impl() -> String {
    let run = |arg: &str| {
        std::process::Command::new("/usr/bin/sw_vers")
            .arg(arg)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    };
    match (run("-productVersion"), run("-buildVersion")) {
        (Some(v), Some(b)) => format!("macOS {v} ({b})"),
        (Some(v), None) => format!("macOS {v}"),
        _ => "macOS".into(),
    }
}

#[cfg(windows)]
fn os_impl() -> String {
    use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    const KEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    let get = |v: &str| crate::webview2::reg_string(HKEY_LOCAL_MACHINE, KEY, v).filter(|s| !s.is_empty());
    let build = get("CurrentBuildNumber").unwrap_or_default();
    let mut name = get("ProductName").unwrap_or_else(|| "Windows".into());
    // ProductName still says "Windows 10" on Windows 11.
    if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
        name = name.replace("Windows 10", "Windows 11");
    }
    let display = get("DisplayVersion").or_else(|| get("ReleaseId")).unwrap_or_default();
    let mut out = name;
    if !display.is_empty() {
        out.push(' ');
        out.push_str(&display);
    }
    if !build.is_empty() {
        out.push_str(&format!(" (build {build})"));
    }
    out
}

#[cfg(not(any(windows, target_os = "macos")))]
fn os_impl() -> String {
    std::env::consts::OS.to_string()
}

/// CPU architecture: this process, plus the machine's when it differs
/// (an x64 build under emulation on ARM).
pub fn arch_description() -> String {
    let process = std::env::consts::ARCH;
    let machine = if cfg!(windows) {
        std::env::var("PROCESSOR_ARCHITEW6432")
            .or_else(|_| std::env::var("PROCESSOR_ARCHITECTURE"))
            .ok()
    } else {
        None
    };
    match machine {
        Some(m) if !m.eq_ignore_ascii_case("amd64") || process != "x86_64" => format!("{process} (cpu {m})"),
        _ => process.to_string(),
    }
}

/// The game's (Electron shell's) log, when it exists:
/// `XLQY_LOG_DIR`, else `%LOCALAPPDATA%\XLQY\logs` (Windows) or
/// `~/Library/Logs/XLQY` (macOS); file `xlqy.log`.
pub fn game_log_file() -> Option<PathBuf> {
    let dir = if let Some(d) = std::env::var_os("XLQY_LOG_DIR").filter(|v| !v.is_empty()) {
        PathBuf::from(d)
    } else if cfg!(windows) {
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("XLQY").join("logs")
    } else {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Logs/XLQY")
    };
    let file = dir.join("xlqy.log");
    file.is_file().then_some(file)
}

/// Show `dir` in Explorer / Finder (created first if missing).
pub fn open_folder(dir: &Path) -> anyhow::Result<()> {
    let _ = fs::create_dir_all(dir);
    let program = if cfg!(windows) { "explorer" } else { "open" };
    std::process::Command::new(program).arg(dir).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_directory_is_replaced_in_both_slash_styles_and_any_case() {
        // Arrange
        let r = Redactor::new("C:\\Users\\Wang Li", "%USERPROFILE%", true);
        let text = "dir c:\\users\\wang li\\AppData\\Local\\XLQY url file:///C:/Users/Wang Li/x";

        // Act
        let out = r.redact(text);

        // Assert
        assert_eq!(out, "dir %USERPROFILE%\\AppData\\Local\\XLQY url file:///%USERPROFILE%/x");
    }

    #[test]
    fn macos_home_becomes_a_tilde_and_chinese_paths_survive() {
        // Arrange
        let r = Redactor::new("/Users/小明", "~", false);

        // Act
        let out = r.redact("[/Users/小明/Library/Application Support/XLQY Games/xlqy] commit 10");

        // Assert
        assert_eq!(out, "[~/Library/Application Support/XLQY Games/xlqy] commit 10");
    }

    #[test]
    fn credentials_are_redacted_but_digests_and_urls_stay() {
        // Arrange
        let sha = "29144ff0".repeat(8);
        let sig = "ab".repeat(64);
        let text = format!(
            "GET https://dl.example.com/v1/keys.xsg?n=1a2b&token=s3cr3t: 276 bytes; x-api-key: user:abc \
             Authorization: Bearer eyJhbGciOiJIUzI1NiJ9 blob {sha} sig {sig} k=Zm9vYmFyQmF6UXV4MTIzNDU2Nzg5MEFCQ0RFRkdISUpL"
        );

        // Act
        let out = redact_secrets(&text);

        // Assert
        assert!(out.contains("keys.xsg?n=1a2b&token=<redacted>: 276 bytes"), "{out}");
        assert!(out.contains("x-api-key: <redacted>"), "{out}");
        assert!(out.contains("Authorization: <redacted>"), "{out}");
        assert!(!out.contains("eyJhbGci"), "{out}");
        assert!(out.contains(&sha), "{out}");
        assert!(!out.contains(&sig), "{out}");
        assert!(!out.contains("Zm9vYmFy"), "{out}");
    }

    #[test]
    fn report_has_the_header_and_the_log_tail_newest_last() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let log = home.join("Logs/launcher.log");
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        let mut body = String::new();
        for i in 0..600 {
            body.push_str(&format!("line {i}\n"));
        }
        body.push_str(&format!("GET https://dl.example.com/v1/keys.xsg: FAILED (attempt 1): timeout [{}]\n", home.display()));
        fs::write(&log, body).unwrap();
        let info = Info {
            launcher_version: "0.3.2".into(),
            launcher_build_seq: 5,
            game: Some(("0.8.0".into(), 10)),
            channel: "stable".into(),
            os: "macOS 15.1 (24B83)".into(),
            arch: "aarch64".into(),
            install_dir: home.join("Library/Application Support/XLQY Games/xlqy"),
            primary_mirrors: vec!["https://dl.example.com/".into()],
            backup_mirrors: vec!["http://192.0.2.10:3000/".into()],
            launcher_log: log.clone(),
            game_log: None,
            last_error: Some("网络连接失败\n（详情：timeout）".into()),
        };
        let redactor = Redactor::new(&home.display().to_string(), "~", false);

        // Act
        let report = build(&info, &redactor);
        let text = report.text();

        // Assert
        assert!(text.starts_with("XLQY launcher diagnostics\n"), "{text}");
        // Paths keep this platform's separators after `~`.
        let tilde = Path::new("~");
        let install = format!("install_dir: {}", tilde.join("Library/Application Support/XLQY Games/xlqy").display());
        let log_line = format!("launcher_log: {}", tilde.join("Logs/launcher.log").display());
        for want in [
            install.as_str(),
            log_line.as_str(),
            "launcher: 0.3.2 (build 5)",
            "game: 0.8.0 (build 10)",
            "channel: stable",
            "os: macOS 15.1 (24B83)",
            "arch: aarch64",
            "mirrors (primary): https://dl.example.com/",
            "mirrors (backup): http://192.0.2.10:3000/",
            "game_log: none",
            "last_error: 网络连接失败 （详情：timeout）",
        ] {
            assert!(text.contains(want), "missing {want:?} in\n{text}");
        }
        assert!(!text.contains(&home.display().to_string()), "home leaked:\n{text}");
        let lines = &report.sections[0].1;
        assert_eq!(lines.len(), TAIL_LINES);
        assert_eq!(lines[0].text, "line 101");
        let last = lines.last().unwrap();
        assert_eq!(last.level, Level::Error);
        assert!(last.text.ends_with("timeout [~]"), "{}", last.text);
    }

    #[test]
    fn a_short_log_after_rotation_is_completed_from_the_previous_file() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("launcher.log");
        fs::write(dir.path().join("launcher.log.1"), "old 1\nold 2\n").unwrap();
        fs::write(&log, "new 1\n").unwrap();

        // Act
        let lines = tail_lines(&log, 2);

        // Assert
        assert_eq!(lines, vec!["old 2".to_string(), "new 1".to_string()]);
    }

    #[test]
    fn retries_are_warnings_and_failures_are_errors() {
        // Arrange
        let texts = ["attempt 0 failed https://x: timeout", "blob ab: trying backup mirror http://m/", "verify keys.xsg: ok"];

        // Act
        let levels: Vec<Level> = texts.iter().map(|t| classify(t).level).collect();

        // Assert
        assert_eq!(levels, vec![Level::Error, Level::Warn, Level::Info]);
    }
}
