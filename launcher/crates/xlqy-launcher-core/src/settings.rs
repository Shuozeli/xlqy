//! Launcher settings (install location, channel, mirrors, speed limits,
//! game display language),
//! stored as a small versioned `key=value` text file in the launcher's
//! config directory. Unknown format versions or keys fail closed.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};

use crate::remote::DEFAULT_BASE_URL;

pub const FORMAT: &str = "xlqy-launcher-settings-1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub install_dir: PathBuf,
    pub channel: String,
    pub base_urls: Vec<String>,
    pub concurrency: usize,
    pub limit_rate: Option<u64>,
    /// 界面语言 / Language passed to the game (`zh` or `en`, i18n design
    /// §3.1). `None` until the player chooses one: the game then follows
    /// its own remembered choice or the system language
    /// ([`crate::i18n::effective_locale`]).
    pub locale: Option<String>,
}

/// Display languages the game accepts (`--locale=<code>`).
pub const LOCALES: &[&str] = &["zh", "en"];

pub fn validate_locale(value: &str) -> Result<()> {
    ensure!(LOCALES.contains(&value), "unknown locale {value:?}");
    Ok(())
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            install_dir: default_install_dir(),
            channel: "stable".into(),
            base_urls: vec![DEFAULT_BASE_URL.into()],
            concurrency: 6,
            limit_rate: None,
            locale: None,
        }
    }
}

/// Design §1.3 defaults (per user, no admin rights).
pub fn default_install_dir() -> PathBuf {
    if cfg!(windows) {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:\\XLQY"));
        base.join("XLQY").join("game")
    } else {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        home.join("Library/Application Support/XLQY Games/xlqy")
    }
}

pub fn encode(s: &Settings) -> String {
    let mut out = format!("format={FORMAT}\n");
    out.push_str(&format!("install_dir={}\n", s.install_dir.display()));
    out.push_str(&format!("channel={}\n", s.channel));
    for url in &s.base_urls {
        out.push_str(&format!("base_url={url}\n"));
    }
    out.push_str(&format!("concurrency={}\n", s.concurrency));
    if let Some(rate) = s.limit_rate {
        out.push_str(&format!("limit_rate={rate}\n"));
    }
    if let Some(locale) = &s.locale {
        out.push_str(&format!("locale={locale}\n"));
    }
    out
}

pub fn decode(text: &str) -> Result<Settings> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    ensure!(
        lines.next() == Some(&format!("format={FORMAT}")),
        "unsupported settings format"
    );
    let mut s = Settings {
        base_urls: Vec::new(),
        ..Settings::default()
    };
    for line in lines {
        let (key, value) = line.split_once('=').context("settings line without '='")?;
        match key {
            "install_dir" => s.install_dir = PathBuf::from(value),
            "channel" => {
                xlqy_dist_core::channel_codec::validate_channel_name(value)?;
                s.channel = value.to_string();
            }
            "base_url" => s.base_urls.push(value.to_string()),
            "concurrency" => s.concurrency = value.parse().context("concurrency")?,
            "limit_rate" => s.limit_rate = Some(value.parse().context("limit_rate")?),
            "locale" => {
                validate_locale(value)?;
                s.locale = Some(value.to_string());
            }
            other => bail!("unknown settings key {other:?}"),
        }
    }
    if s.base_urls.is_empty() {
        s.base_urls.push(DEFAULT_BASE_URL.into());
    }
    Ok(s)
}

/// Defaults when the file does not exist yet.
pub fn load(path: &Path) -> Result<Settings> {
    match fs::read_to_string(path) {
        Ok(text) => decode(&text).with_context(|| format!("settings {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(e.into()),
    }
}

pub fn save(path: &Path, s: &Settings) -> Result<()> {
    crate::fsutil::write_durable(path, encode(s).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip() {
        // Arrange
        let s = Settings {
            install_dir: PathBuf::from("/Volumes/游戏/xlqy"),
            channel: "beta".into(),
            base_urls: vec!["https://a.example/".into(), "https://b.example/".into()],
            concurrency: 3,
            limit_rate: Some(1_000_000),
            locale: Some("en".into()),
        };

        // Act
        let back = decode(&encode(&s)).unwrap();

        // Assert
        assert_eq!(back, s);
    }

    #[test]
    fn unknown_key_fails_closed() {
        // Arrange
        let text = format!("format={FORMAT}\nfallback_json=1\n");

        // Act
        let result = decode(&text);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn settings_without_a_locale_follow_the_system_language() {
        // Arrange
        let text = format!("format={FORMAT}\ninstall_dir=/tmp/xlqy\nchannel=stable\n");

        // Act
        let s = decode(&text).unwrap();

        // Assert
        assert_eq!(s.locale, None);
    }

    #[test]
    fn unknown_locale_fails_closed() {
        // Arrange
        let text = format!("format={FORMAT}\nlocale=fr\n");

        // Act
        let result = decode(&text);

        // Assert
        assert!(result.is_err());
    }
}
