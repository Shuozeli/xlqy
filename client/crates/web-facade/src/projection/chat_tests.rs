use xlqy_core::{chat_channel, ChatLine, SystemLineKind, WorldSnapshot};

#[test]
fn chat_summary_keeps_every_raw_index_and_filters_by_kind() {
    use SystemLineKind::*;
    let system = |system_kind, text: &str| ChatLine {
        channel: chat_channel::SYSTEM,
        text: text.into(),
        system_kind,
        ..Default::default()
    };
    let world = WorldSnapshot {
        chat_log: vec![
            system(Other, "滤装"),
            system(Gain, "你得到了10经验"),
            system(Gain, "你得到了20经验"),
            system(Refusal, "无法使用"),
            system(Celebration, "喜报"),
            system(Announcement, "公告"),
            ChatLine {
                channel: chat_channel::PRIVATE,
                from: "甲".into(),
                ..system(Gain, "你得到了30经验")
            },
        ]
        .into(),
        ..Default::default()
    };

    let (lines, kinds, summaries) = super::chat::project(&world);

    assert_eq!(kinds, [1, 6, 7, 4, 5, 1, 2]);
    assert_eq!(lines[1], "【系】你得到了10经验");
    assert_eq!(lines[2], "【系】你得到了20经验");
    assert_eq!(summaries[2], "【系】经验+30");
    assert_eq!(summaries.iter().filter(|text| !text.is_empty()).count(), 1);
}
