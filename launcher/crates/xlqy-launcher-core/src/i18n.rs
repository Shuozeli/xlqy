//! English text for the launcher's native dialogs (the Windows uninstall
//! message boxes run without the webview, so they cannot use `ui/i18n.js`).
//!
//! The table is generated from `data/i18n/en/ui.launcher.json` by
//! `tools/i18n/export_shell_tables.py` (`i18n_table.rs`); nothing reads JSON
//! at runtime. The Chinese literal is the key; a text without an entry is
//! shown in Chinese.

#[rustfmt::skip]
#[path = "i18n_table.rs"]
mod table;

use crate::settings::Settings;

/// The game's display language: the launcher setting when the player chose
/// one, otherwise the system language (`zh` for Chinese, `en` otherwise).
pub fn effective_locale(settings: &Settings) -> &str {
    settings.locale.as_deref().unwrap_or_else(|| system_locale())
}

/// The language of this installation's native dialogs and window title: the
/// saved launcher setting, else the system language. An unreadable settings
/// file counts as "nothing chosen" (the dialogs must still show).
pub fn installed_locale() -> String {
    let paths = crate::paths::InstallPaths::detect();
    let chosen = crate::settings::load(&paths.settings_file()).unwrap_or_default();
    effective_locale(&chosen).to_owned()
}

/// `zh` when the user's UI language is Chinese, `en` otherwise.
pub fn system_locale() -> &'static str {
    locale_of_language(&system_language())
}

/// `zh` for a `zh*` language tag or Windows Chinese LANGID, `en` otherwise.
pub fn locale_of_language(language: &str) -> &'static str {
    if language.to_ascii_lowercase().starts_with("zh") {
        "zh"
    } else {
        "en"
    }
}

#[cfg(windows)]
fn system_language() -> String {
    // PRIMARYLANGID(GetUserDefaultUILanguage()) == LANG_CHINESE (0x04).
    let langid = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    if langid & 0x03ff == 0x04 {
        "zh".into()
    } else {
        "en".into()
    }
}

#[cfg(not(windows))]
fn system_language() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()))
        .unwrap_or_default()
}

/// `source` in `locale`.
pub fn t<'a>(locale: &str, source: &'a str) -> &'a str {
    if locale != "en" {
        return source;
    }
    table::EN
        .binary_search_by(|(key, _)| (*key).cmp(source))
        .map_or(source, |index| table::EN[index].1)
}

/// A one-argument `{}` template in `locale`, filled with `value`.
pub fn tf(locale: &str, template: &str, value: &str) -> String {
    t(locale, template).replacen("{}", value, 1)
}

/// `日志文件：<launcher log>` for native failure boxes (Setup, uninstall,
/// WebView2), so a player can find the log to send to support.
pub fn log_file_line(locale: &str) -> String {
    tf(locale, "日志文件：{}", &crate::logfile::log_file().display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sorted_for_binary_search() {
        // Arrange
        let keys: Vec<&str> = table::EN.iter().map(|(key, _)| *key).collect();

        // Act
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();

        // Assert
        assert_eq!(keys, sorted);
    }

    #[test]
    fn uninstall_dialogs_are_english_for_english_players() {
        // Arrange
        let confirm = "确定要卸载仙侣奇缘2吗？\n游戏和启动器会被删除，存档会保留。";

        // Act
        let text = t("en", confirm);
        let failed = tf("en", "卸载失败：{}", "disk full");

        // Assert
        assert!(text.is_ascii() && text != confirm, "{text}");
        assert!(failed.is_ascii() && failed.contains("disk full"), "{failed}");
        assert_eq!(t("en", "仙侣奇缘2"), "Xian Lv Qi Yuan 2");
    }

    #[test]
    fn chinese_players_keep_the_source_text() {
        // Arrange
        let source = "仙侣奇缘2 已卸载。存档仍保留在本机。";

        // Act
        let text = t("zh", source);

        // Assert
        assert_eq!(text, source);
    }

    #[test]
    fn system_language_tags_map_to_game_locales() {
        // Arrange
        let tags = ["zh-CN", "zh_TW.UTF-8", "en-US", "fr_FR.UTF-8", ""];

        // Act
        let locales: Vec<&str> = tags.iter().map(|tag| locale_of_language(tag)).collect();

        // Assert
        assert_eq!(locales, ["zh", "zh", "en", "en", "en"]);
    }

    #[test]
    fn a_chosen_setting_wins_over_the_system_language() {
        // Arrange
        let settings = Settings {
            locale: Some("zh".into()),
            ..Settings::default()
        };

        // Act
        let locale = effective_locale(&settings);

        // Assert
        assert_eq!(locale, "zh");
    }
}
