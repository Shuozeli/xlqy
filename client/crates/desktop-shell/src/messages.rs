//! The shell's own few texts in both languages (desktop/electron/i18n.js).

const ENGLISH: [(&str, &str); 3] = [
    ("仙侣奇缘", "Xian Lv Qi Yuan"),
    (
        "最多同时运行 8 个游戏窗口",
        "You can run up to 8 game windows at the same time",
    ),
    (
        "离线模式只能运行一个游戏窗口",
        "Offline mode can run only one game window",
    ),
];

/// Whether the system's first language is Chinese; so is an unknown one.
pub fn system_is_chinese() -> bool {
    sys_locale::get_locale().is_none_or(|tag| tag.to_ascii_lowercase().starts_with("zh"))
}

/// `text` for the player's language; texts without a translation (paths,
/// developer hints) stay Chinese.
pub fn localized(chinese: bool, text: &str) -> String {
    if chinese {
        return text.to_owned();
    }
    ENGLISH
        .iter()
        .find(|(source, _)| *source == text)
        .map_or(text, |(_, english)| english)
        .to_owned()
}

/// 仙侣奇缘, numbered from the second window on.
pub fn window_title(chinese: bool, slot: usize) -> String {
    let name = localized(chinese, "仙侣奇缘");
    if slot == 0 {
        name
    } else {
        format!("{name} ({})", slot + 1)
    }
}

pub fn startup_failed(chinese: bool, reason: &str) -> String {
    let reason = localized(chinese, reason);
    if chinese {
        format!("启动失败：{reason}")
    } else {
        format!("Failed to launch: {reason}")
    }
}

pub fn server_exited(chinese: bool, status: &str) -> String {
    if chinese {
        format!("游戏服务已退出（{status}）。")
    } else {
        format!("Game service exited ({status}).")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_windows_are_numbered() {
        // Arrange
        let slots = [0, 2];

        // Act
        let titles = slots.map(|slot| window_title(true, slot));

        // Assert
        assert_eq!(titles, ["仙侣奇缘", "仙侣奇缘 (3)"]);
    }

    #[test]
    fn untranslated_details_are_kept() {
        // Arrange
        let reason = "找不到游戏内容目录：/games";

        // Act
        let message = startup_failed(false, reason);

        // Assert
        assert_eq!(message, "Failed to launch: 找不到游戏内容目录：/games");
    }
}
