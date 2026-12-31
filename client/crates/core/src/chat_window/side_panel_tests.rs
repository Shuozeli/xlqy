use super::*;
use crate::chat_route::chat_channel;
use crate::ChatLine;

#[test]
fn projects_chat_places_and_system_filters_and_serializes_valid_json() {
    let mut model = UiModel::default();
    let mut world = WorldSnapshot::default();
    world.char.name = "大侠".into();
    world.chat_log = std::sync::Arc::new(vec![
        ChatLine {
            serial: 1,
            channel: chat_channel::WORLD,
            from: "铁牛".into(),
            to: String::new(),
            text: "杭州集合 [杭州城 (1280, 640)]".into(),
            system_kind: SystemLineKind::Other,
            item_receipt: false,
            shown: None,
        },
        ChatLine {
            serial: 2,
            channel: chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: "获得 500 经验".into(),
            system_kind: SystemLineKind::Gain,
            item_receipt: false,
            shown: None,
        },
        ChatLine {
            serial: 3,
            channel: chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: "红名提示".into(),
            system_kind: SystemLineKind::Refusal,
            item_receipt: false,
            shown: None,
        },
        ChatLine {
            serial: 4,
            channel: chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: "恭喜『乙』兑换获得神兵".into(),
            system_kind: SystemLineKind::Celebration,
            item_receipt: false,
            shown: None,
        },
    ]);

    let snap = project_side_chat(&model, &world, true);
    assert!(snap.in_world);
    assert_eq!(snap.system_preset, "all");
    assert_eq!(snap.system_lines.len(), 3);
    assert!(snap.system_filters.iter().any(|f| f.id == "celebration" && f.enabled));
    assert!(snap.chat_lines.iter().any(|l| {
        l.serial == 1
            && l.parts.iter().any(|p| {
                matches!(p, SideChatPart::Place { map, x: 1280, y: 640, .. } if map == "杭州城")
            })
    }));

    // Tab-delimited wire serialization carries header, draft, place parts, and system lines.
    let wire = snap.to_wire_lines();
    assert!(wire.starts_with("H\t1\t"));
    assert!(wire.contains("\t0\tall\n"));
    assert!(wire.contains("\nD\t0\t\n"));
    assert_eq!(wire.lines().filter(|l| l.starts_with("S\t")).count(), 3);
    assert!(wire.contains("S\t4\tcelebration\n"));
    assert!(wire.contains("P\tplace\t"));

    // Regular System lines are excluded from the top 「综合」 tab so they don't duplicate
    // the dedicated bottom 「系统消息」 box.
    assert!(snap.chat_lines.iter().all(|l| l.channel != chat_channel::SYSTEM));
    assert_eq!(snap.chat_lines.len(), 1);
    assert_eq!(snap.chat_lines[0].serial, 1);

    // Turning on 「精简」 hides Gain + Celebration lines in the projected system box immediately.
    model.chat_window.system_box.toggle_short();
    let short_snap = project_side_chat(&model, &world, true);
    assert!(short_snap.system_short);
    assert_eq!(short_snap.system_preset, "compact");
    assert_eq!(short_snap.system_lines.len(), 1);
    assert_eq!(short_snap.system_lines[0].serial, 3);

    // Turning on 「仅重要」 hides Refusal as well.
    model.chat_window.system_box.apply_preset(SystemFilterPreset::Important);
    let important_snap = project_side_chat(&model, &world, true);
    assert!(!important_snap.system_short);
    assert_eq!(important_snap.system_preset, "important");
    assert_eq!(important_snap.system_lines.len(), 0);
}

#[test]
fn parses_clickable_boss_coordinates_inside_system_lines_and_syncs_draft_revision() {
    let mut model = UiModel::default();
    let mut world = WorldSnapshot::default();
    world.char.name = "大侠".into();
    world.chat_log = std::sync::Arc::new(vec![ChatLine {
        serial: 10,
        channel: chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text: "【世界Boss】「武当魔尊」刷新于 [武当山 (1280, 960)]，速去讨伐！".into(),
        system_kind: SystemLineKind::Announcement,
        item_receipt: false,
        shown: None,
    }]);

    // Trigger @ mention to verify draft + draft_rev flow to wire output.
    crate::reduce(&mut model, UiEvent::ChatMention("铁牛".into()));

    let snap = project_side_chat(&model, &world, true);
    assert_eq!(snap.chat_lines.len(), 0);
    assert_eq!(snap.system_lines.len(), 1);
    assert!(snap.system_lines[0].parts.iter().any(|p| {
        matches!(
            p,
            SideChatPart::Place { map, x: 1280, y: 960, .. } if map == "武当山"
        )
    }));
    assert_eq!(snap.draft, "@铁牛 ");
    assert_eq!(snap.draft_rev, 1);

    let wire = snap.to_wire_lines();
    assert!(wire.contains("D\t1\t@铁牛 \n"));
    assert!(wire.contains("S\t10\tannouncement\n"));
    assert!(wire.contains("P\tplace\t武当山 10,15\t武当山\t1280\t960\n"));
}

#[test]
fn converts_side_chat_actions_to_typed_ui_events_and_skips_blank_submit() {
    let actions = vec![
        SideChatAction::Focus { focused: true },
        SideChatAction::SetTab { tab: "world".into() },
        SideChatAction::SetChannel { channel: "team".into() },
        SideChatAction::SetDraft { text: "组队 ".into() },
        SideChatAction::Submit { text: "  ".into() },
        SideChatAction::Submit { text: "组队啦".into() },
        SideChatAction::Place { map: "杭州城".into(), x: 1280, y: 640 },
        SideChatAction::SystemShort,
        SideChatAction::SystemPreset { preset: "important".into() },
        SideChatAction::SystemKind { kind: "celebration".into() },
        SideChatAction::SystemClear,
        SideChatAction::Focus { focused: false },
    ];
    let events: Vec<UiEvent> = actions
        .into_iter()
        .flat_map(SideChatAction::into_ui_events)
        .collect();
    assert_eq!(events.len(), 11);
    assert!(matches!(events[0], UiEvent::ChatFocus(ChatFocus::Popup)));
    assert!(matches!(events[1], UiEvent::ChatTab(ChatTab::World)));
    assert!(matches!(events[2], UiEvent::ChatChannel(ChatChannel::Team)));
    assert!(matches!(&events[3], UiEvent::ChatDraftChanged(t) if t == "组队 "));
    assert!(matches!(&events[4], UiEvent::ChatSubmit(t) if t == "组队啦"));
    assert!(matches!(&events[5], UiEvent::ChatPlace(c) if c.map_name == "杭州城" && c.x == 1280));
    assert!(matches!(events[6], UiEvent::SystemBoxShort));
    assert!(matches!(events[7], UiEvent::SystemBoxPreset(SystemFilterPreset::Important)));
    assert!(matches!(events[8], UiEvent::SystemBoxKind(SystemLineKind::Celebration)));
    assert!(matches!(events[9], UiEvent::SystemBoxClear));
    assert!(matches!(events[10], UiEvent::ChatFocus(ChatFocus::None)));
}
