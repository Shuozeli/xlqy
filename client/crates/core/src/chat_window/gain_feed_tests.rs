use super::{gain_feed, side_panel::project_side_chat, SystemFilterPreset};
use crate::{chat_channel, ChatLine, SystemLineKind, UiModel, WorldSnapshot};

fn gain(serial: u64, text: &str) -> ChatLine {
    ChatLine {
        channel: chat_channel::SYSTEM,
        system_kind: SystemLineKind::Gain,
        text: text.into(),
        serial,
        ..Default::default()
    }
}

#[test]
fn merges_mixed_receipts_without_adding_balance_deltas_to_recycling() {
    let log = [
        gain(
            1,
            "【自动回收】击杀「甲」掉落装备已回收，获得 1亿2万3千45 钱、7 元神",
        ),
        gain(2, "你得到了1万 钱"),
        gain(3, "你得到了5经验"),
        gain(
            4,
            "【自动回收】击杀「乙」掉落装备已回收，获得 9 钱、11 元神",
        ),
        gain(5, "你得到了6经验"),
        gain(6, "你得到了30元神"),
    ];

    let feed = gain_feed(log.iter().rev()).collect::<Vec<_>>();

    assert_eq!(feed.len(), 1);
    assert_eq!(feed[0].1, 6);
    assert_eq!(feed[0].0.serial, 6);
    assert_eq!(
        feed[0].0.text,
        "自动回收×2 100023054钱 + 18元神 · 钱+10000 · 经验+11 · 元神+30"
    );
    assert_eq!(log[5].text, "你得到了30元神");
}

#[test]
fn unsupported_text_losses_and_important_lines_are_never_absorbed() {
    for barrier in [
        gain(2, "你失去了10经验"),
        gain(2, "你得到了18446744073709551616经验"),
        gain(
            2,
            "【自动回收】击杀「甲」掉落装备已回收，获得 20 钱、4 元神。请查看滤装",
        ),
        gain(2, "你得到了1,00 钱"),
        ChatLine {
            system_kind: SystemLineKind::Announcement,
            ..gain(2, "你得到了20经验")
        },
        ChatLine {
            item_receipt: true,
            ..gain(2, "你得到了20经验")
        },
        ChatLine {
            channel: chat_channel::WORLD,
            ..gain(2, "你得到了20经验")
        },
    ] {
        let log = [gain(1, "你得到了5经验"), barrier, gain(3, "你得到了7经验")];
        let feed = gain_feed(log.iter()).collect::<Vec<_>>();
        assert_eq!(feed.len(), 3);
        assert_eq!(feed[1].0.as_ref(), &log[1]);
    }
}

#[test]
fn localized_receipts_and_large_totals_are_exact() {
    let log = [
        gain(
            1,
            "[Auto Recycle] Gear from A was recycled for 1,000 coins and 0 Numen",
        ),
        gain(2, "You got 2,000 coins."),
        gain(3, "You gained 18446744073709551615 EXP."),
        gain(4, "You gained 1 EXP."),
    ];

    let (row, count) = crate::i18n::with_ui_locale(crate::i18n::Locale::En, || {
        gain_feed(log.iter().rev()).next().unwrap()
    });

    assert_eq!(count, 4);
    assert!(row.text.contains("1000") && row.text.contains("2000"));
    assert!(row.text.contains("18446744073709551616"));
}

#[test]
fn side_feed_filters_before_merging_and_preserves_history() {
    let mut model = UiModel::default();
    let world = WorldSnapshot {
        chat_log: vec![
            gain(1, "你得到了5经验"),
            gain(2, "你得到了6经验"),
            ChatLine {
                system_kind: SystemLineKind::Other,
                ..gain(3, "【极品掉落】")
            },
        ]
        .into(),
        ..Default::default()
    };
    let rows = || project_side_chat(&model, &world, true).system_lines;
    assert_eq!(rows().len(), 2);
    assert_eq!(rows()[0].serial, 2);
    model.chat_window.system_box.clear(1);
    let visible = project_side_chat(&model, &world, true).system_lines;
    assert_eq!(
        visible[0].parts,
        [super::side_panel::SideChatPart::Text {
            t: "你得到了6经验".into()
        }]
    );
    for preset in [SystemFilterPreset::Important, SystemFilterPreset::Compact] {
        model.chat_window.system_box.apply_preset(preset);
        let visible = project_side_chat(&model, &world, true).system_lines;
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].serial, 3);
    }
    assert_eq!(world.chat_log.len(), 3);
}
