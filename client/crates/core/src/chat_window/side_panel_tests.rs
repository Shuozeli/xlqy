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
    ]);

    let snap = project_side_chat(&model, &world, true);
    assert!(snap.in_world);
    assert_eq!(snap.system_lines.len(), 2);
    assert!(snap.chat_lines.iter().any(|l| {
        l.serial == 1
            && l.parts.iter().any(|p| {
                matches!(p, SideChatPart::Place { map, x: 1280, y: 640, .. } if map == "杭州城")
            })
    }));

    // Tab-delimited wire serialization carries header, place parts, and system lines.
    let wire = snap.to_wire_lines();
    assert!(wire.starts_with("H\t1\t"));
    assert_eq!(wire.lines().filter(|l| l.starts_with("S\t")).count(), 2);
    assert!(wire.contains("P\tplace\t"));

    // Turning on 「精简」 hides Gain lines in the projected system box immediately.
    model.chat_window.system_box.toggle_short();
    let short_snap = project_side_chat(&model, &world, true);
    assert!(short_snap.system_short);
    assert_eq!(short_snap.system_lines.len(), 1);
    assert_eq!(short_snap.system_lines[0].serial, 3);
}

#[test]
fn converts_side_chat_actions_to_typed_ui_events_and_skips_blank_submit() {
    let actions = vec![
        SideChatAction::Focus { focused: true },
        SideChatAction::SetTab { tab: "world".into() },
        SideChatAction::SetChannel { channel: "team".into() },
        SideChatAction::Submit { text: "  ".into() },
        SideChatAction::Submit { text: "组队啦".into() },
        SideChatAction::Place { map: "杭州城".into(), x: 1280, y: 640 },
        SideChatAction::SystemShort,
        SideChatAction::SystemKind { kind: "gain".into() },
        SideChatAction::SystemClear,
        SideChatAction::Focus { focused: false },
    ];
    let events: Vec<UiEvent> = actions
        .into_iter()
        .flat_map(SideChatAction::into_ui_events)
        .collect();
    assert_eq!(events.len(), 9);
    assert!(matches!(events[0], UiEvent::ChatFocus(ChatFocus::Popup)));
    assert!(matches!(events[1], UiEvent::ChatTab(ChatTab::World)));
    assert!(matches!(events[2], UiEvent::ChatChannel(ChatChannel::Team)));
    assert!(matches!(&events[3], UiEvent::ChatSubmit(t) if t == "组队啦"));
    assert!(matches!(&events[4], UiEvent::ChatPlace(c) if c.map_name == "杭州城" && c.x == 1280));
    assert!(matches!(events[5], UiEvent::SystemBoxShort));
    assert!(matches!(events[6], UiEvent::SystemBoxKind(SystemLineKind::Gain)));
    assert!(matches!(events[7], UiEvent::SystemBoxClear));
    assert!(matches!(events[8], UiEvent::ChatFocus(ChatFocus::None)));
}
