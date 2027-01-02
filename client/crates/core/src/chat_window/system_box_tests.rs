use super::*;
use crate::chat_route::{chat_channel, push_capped_line};
use crate::event::UiEvent;
use crate::{ChatLine, SystemLineKind, UiModel};

fn line(system_kind: SystemLineKind, serial: u64) -> ChatLine {
    ChatLine {
        channel: chat_channel::SYSTEM,
        text: "话".into(),
        system_kind,
        serial,
        ..Default::default()
    }
}

fn observed(model: &mut UiModel, count: usize) -> Vec<ChatLine> {
    let mut log = Vec::new();
    for _ in 0..count {
        push_capped_line(&mut log, line(SystemLineKind::Gain, 0));
    }
    model.chat_window.observe(&log, "我", Moment::default());
    log
}

#[test]
fn nothing_is_hidden_until_the_player_asks_for_it() {
    // Arrange
    let system_box = SystemBox::default();
    let kinds = HIDEABLE_KINDS
        .into_iter()
        .chain([SystemLineKind::Other, SystemLineKind::Announcement]);

    // Act
    let shown = kinds.map(|kind| system_box.shows(&line(kind, 1))).collect::<Vec<_>>();

    // Assert
    assert_eq!(shown, [true; 8]);
    assert_eq!(system_box.active_preset(), Some(SystemFilterPreset::All));
}

#[test]
fn the_short_view_leaves_out_gain_and_celebration() {
    // Arrange
    let mut system_box = SystemBox::default();

    // Act
    system_box.toggle_short();

    // Assert
    assert!(system_box.is_short());
    assert_eq!(system_box.active_preset(), Some(SystemFilterPreset::Compact));
    assert!(!system_box.shows(&line(SystemLineKind::Gain, 1)));
    assert!(!system_box.shows(&line(SystemLineKind::Celebration, 1)));
    assert!(system_box.shows(&line(SystemLineKind::Loot, 1)));
    assert!(system_box.shows(&line(SystemLineKind::Refusal, 1)));
    assert!(system_box.shows(&line(SystemLineKind::Assistant, 1)));
    assert!(system_box.shows(&line(SystemLineKind::Social, 1)));
    assert!(system_box.shows(&line(SystemLineKind::Announcement, 1)));
    assert!(system_box.shows(&line(SystemLineKind::Other, 1)));
}

#[test]
fn important_preset_keeps_only_announcements_and_general_notices() {
    // Arrange
    let mut system_box = SystemBox::default();

    // Act
    system_box.apply_preset(SystemFilterPreset::Important);

    // Assert
    assert_eq!(system_box.active_preset(), Some(SystemFilterPreset::Important));
    assert!(!system_box.is_short());
    for kind in HIDEABLE_KINDS {
        assert!(!system_box.shows(&line(kind, 1)), "{kind:?} should be hidden");
    }
    assert!(system_box.shows(&line(SystemLineKind::Announcement, 1)));
    assert!(system_box.shows(&line(SystemLineKind::Other, 1)));

    // Switching from Important -> Compact restores non-spam kinds.
    system_box.toggle_short();
    assert_eq!(system_box.active_preset(), Some(SystemFilterPreset::Compact));
    assert!(system_box.shows(&line(SystemLineKind::Loot, 1)));
    assert!(!system_box.shows(&line(SystemLineKind::Celebration, 1)));
}

#[test]
fn auto_recycle_gain_lines_are_hidden_in_important_and_compact_presets() {
    let recycle = ChatLine {
        channel: crate::chat_channel::SYSTEM,
        system_kind: SystemLineKind::Gain,
        text: "【自动回收】击杀「野猪」掉落装备已回收，获得 120 钱、5 元神".into(),
        serial: 10,
        ..Default::default()
    };
    let rare_drop = ChatLine {
        channel: crate::chat_channel::SYSTEM,
        system_kind: SystemLineKind::Other,
        text: "【极品掉落】击杀「幽冥血王」获得「青锋剑」（词条3条，金词条1条），已存入背包！".into(),
        serial: 11,
        ..Default::default()
    };
    let mut system_box = SystemBox::default();
    assert!(system_box.shows(&recycle));

    for preset in [SystemFilterPreset::Compact, SystemFilterPreset::Important] {
        system_box.apply_preset(preset);
        assert!(
            !system_box.shows(&recycle),
            "auto-recycle Gain line must be hidden under {preset:?}"
        );
        assert!(
            system_box.shows(&rare_drop),
            "rare drop notice must remain visible under {preset:?}"
        );
    }
}

#[test]
fn legacy_five_char_hidden_string_preserves_bits_and_defaults_celebration_visible() {
    // Arrange
    let mut system_box = SystemBox::default();

    // Act: legacy 5-char mask (Loot=bit1 and Social=bit4 hidden).
    system_box.restore_hidden("01001");

    // Assert
    assert!(!system_box.hides(SystemLineKind::Gain));
    assert!(system_box.hides(SystemLineKind::Loot));
    assert!(!system_box.hides(SystemLineKind::Refusal));
    assert!(!system_box.hides(SystemLineKind::Assistant));
    assert!(system_box.hides(SystemLineKind::Social));
    assert!(!system_box.hides(SystemLineKind::Celebration));
    assert_eq!(system_box.encode_hidden(), "010010");
    assert_eq!(system_box.active_preset(), None);

    // Round-trip 6-char Compact mask (Gain=bit0 and Celebration=bit5 hidden).
    system_box.restore_hidden("100001");
    assert_eq!(system_box.active_preset(), Some(SystemFilterPreset::Compact));
    assert!(system_box.hides(SystemLineKind::Celebration));
}

#[test]
fn severity_colors_are_distinct_across_system_kinds() {
    let all = [
        SystemLineKind::Announcement,
        SystemLineKind::Other,
        SystemLineKind::Refusal,
        SystemLineKind::Loot,
        SystemLineKind::Celebration,
        SystemLineKind::Gain,
        SystemLineKind::Assistant,
        SystemLineKind::Social,
    ];
    let colors: std::collections::HashSet<_> = all.into_iter().map(kind_color_rgb).collect();
    assert_eq!(colors.len(), all.len());
}

#[test]
fn a_second_click_on_the_short_view_brings_the_lines_back() {
    // Arrange
    let mut system_box = SystemBox::default();
    system_box.toggle_short();

    // Act
    system_box.toggle_short();

    // Assert
    assert_eq!(system_box, SystemBox::default());
}

#[test]
fn an_announcement_cannot_be_hidden() {
    // Arrange
    let mut system_box = SystemBox::default();

    // Act
    system_box.toggle(SystemLineKind::Announcement);

    // Assert
    assert!(system_box.shows(&line(SystemLineKind::Announcement, 1)));
}

#[test]
fn an_item_receipt_counts_as_loot() {
    // Arrange
    let mut system_box = SystemBox::default();
    let receipt = ChatLine {
        item_receipt: true,
        ..line(SystemLineKind::Other, 1)
    };

    // Act
    system_box.toggle(SystemLineKind::Loot);

    // Assert
    assert!(!system_box.shows(&receipt));
}

#[test]
fn clearing_empties_the_box_and_keeps_the_log() {
    // Arrange
    let mut model = UiModel::default();
    let log = observed(&mut model, 3);

    // Act
    crate::reduce(&mut model, UiEvent::SystemBoxClear);

    // Assert
    let system_box = &model.chat_window.system_box;
    assert!(log.iter().all(|line| !system_box.shows(line)));
    assert!(system_box.shows(&line(SystemLineKind::Gain, 4)));
    assert!(log.iter().all(|line| model.chat_window.shows(line, "我", &[true; 7])));
}

#[test]
fn a_new_log_shows_again_after_clearing() {
    // Arrange
    let mut model = UiModel::default();
    observed(&mut model, 3);
    crate::reduce(&mut model, UiEvent::SystemBoxClear);

    // Act
    let log = observed(&mut model, 1);

    // Assert
    assert!(model.chat_window.system_box.shows(&log[0]));
}

#[test]
fn the_rows_stay_between_three_and_twelve() {
    // Arrange
    let mut system_box = SystemBox::default();
    let before = system_box.rows();

    // Act
    let rows = [0, 7, 200].map(|rows| {
        system_box.set_rows(rows);
        system_box.rows()
    });

    // Assert
    assert_eq!(before, 6);
    assert_eq!(rows, [MIN_ROWS, 7, MAX_ROWS]);
}
