//! 聊天频道切换（本地）+ 发言（发服务器）。
mod common;
use common::sim;
use xlqy_core::chat_window::ChatTab;
use xlqy_core::{
    apply_optimistic_world_event, reduce, ChatChannel, ChatFocus, ChatHistoryKind, ChatLine,
    ChatPlayerAction, ServerAction, UiEvent, UiModel, WorldSnapshot,
};

#[test]
fn default_channel_and_colours_match_the_source_option_defaults() {
    // Arrange + Act
    let s = sim();
    let model = UiModel::default();

    // Assert
    assert_eq!(s.view().chat_channel, ChatChannel::Near);
    assert_eq!(model.chat_colors, [19, 13, 7, 6, 5, 8]);
}

#[test]
fn chat_player_menu_routes_all_source_social_actions() {
    // Arrange
    let cases = [
        (ChatPlayerAction::Friend, "friendadd"),
        (ChatPlayerAction::Block, "blockadd"),
        (ChatPlayerAction::Team, "teaminvite"),
        (ChatPlayerAction::Apply, "teamapply"),
    ];

    for (action, expected_verb) in cases {
        let mut model = UiModel::default();
        reduce(
            &mut model,
            UiEvent::ChatPlayerMenuOpened {
                name: "社交乙".into(),
                x: 120,
                y: 430,
            },
        );

        // Act
        let emitted = reduce(&mut model, UiEvent::ChatPlayerAction(action));

        // Assert
        assert_eq!(emitted.len(), 1);
        assert!(matches!(
            &emitted[0],
            ServerAction::Act { verb, arg, idx }
                if verb == expected_verb && arg == "社交乙" && *idx == 0
        ));
        assert!(model.chat_player_menu.is_none());
    }
}

#[test]
fn chat_player_menu_whisper_selects_private_target_without_a_server_action() {
    // Arrange
    let mut model = UiModel::default();
    reduce(
        &mut model,
        UiEvent::ChatPlayerMenuOpened {
            name: "社交乙".into(),
            x: 120,
            y: 430,
        },
    );

    // Act
    let emitted = reduce(
        &mut model,
        UiEvent::ChatPlayerAction(ChatPlayerAction::Whisper),
    );

    // Assert
    assert!(emitted.is_empty());
    assert_eq!(model.chat_target, "社交乙");
    assert_eq!(model.chat_channel, ChatChannel::Private);
    assert_eq!(model.chat_focus, ChatFocus::Draft);
    assert!(model.chat_player_menu.is_none());
    assert_eq!(model.chat_player_menu_anchor, [120, 430]);
}

#[test]
fn sent_chat_histories_are_unique_most_recent_first_and_selectable() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::ChatChannel(ChatChannel::Private));
    reduce(&mut model, UiEvent::ChatTargetChanged("好友甲".into()));

    // Act
    reduce(&mut model, UiEvent::ChatSubmit("第一句".into()));
    reduce(&mut model, UiEvent::ChatTargetChanged("好友乙".into()));
    model.clock_ms += 2_000;
    reduce(&mut model, UiEvent::ChatSubmit("第二句".into()));
    reduce(&mut model, UiEvent::ChatTargetChanged("好友甲".into()));
    model.clock_ms += 2_000;
    reduce(&mut model, UiEvent::ChatSubmit("第一句".into()));
    reduce(
        &mut model,
        UiEvent::ChatHistoryMenu(ChatHistoryKind::Target),
    );
    reduce(
        &mut model,
        UiEvent::ChatHistorySelected {
            kind: ChatHistoryKind::Target,
            index: 1,
        },
    );

    // Assert
    assert_eq!(model.chat_target_history, ["好友甲", "好友乙"]);
    assert_eq!(model.chat_draft_history, ["第一句", "第二句"]);
    assert_eq!(model.chat_target, "好友乙");
    assert_eq!(model.chat_focus, ChatFocus::Target);
    assert!(model.chat_history_menu.is_none());
}

#[test]
fn chat_and_system_logs_keep_independent_scroll_state() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    reduce(&mut model, UiEvent::ChatScroll(7));
    reduce(&mut model, UiEvent::SystemLogScroll(3));

    // Assert
    assert_eq!(model.chat_scroll, 7);
    assert_eq!(model.system_log_scroll, 3);
}

#[test]
fn switching_channel_is_local() {
    let mut s = sim();
    s.dispatch("channel:组队");
    assert_eq!(s.view().chat_channel, ChatChannel::Team);
    s.dispatch("channel:帮派");
    assert_eq!(s.view().chat_channel, ChatChannel::Guild);
    s.dispatch("channel:World");
    assert_eq!(s.view().chat_channel, ChatChannel::World);
    assert!(s.actions_sent().is_empty(), "切频道不发服务器");
}

#[test]
fn submitting_a_message_sends_chat_action() {
    let mut s = sim();
    s.backend.world.team.members.push(xlqy_core::TeamMember {
        name: "队友".into(),
        ..Default::default()
    });
    s.dispatch("channel:组队");
    s.clear_sent();
    s.dispatch("chat:大家好");
    assert_eq!(s.verbs_sent(), vec!["chat"]);
    let xlqy_core::ServerAction::Chat { channel, text, to, .. } = &s.actions_sent()[0] else {
        panic!("chat must emit a typed chat action")
    };
    assert_eq!((*channel, text.as_str(), to.as_str()), (3, "大家好", ""));
    assert_eq!(s.view().chat_channel, ChatChannel::Team);
}

#[test]
fn private_chat_requires_and_carries_the_typed_target() {
    let mut s = sim();
    s.dispatch("channel:Private");
    s.dispatch("chattarget:好友乙");
    s.clear_sent();
    s.dispatch("chat:悄悄话");
    assert_eq!(
        s.actions_sent(),
        &[xlqy_core::ServerAction::Chat {
            channel: 5,
            text: "悄悄话".into(),
            to: "好友乙".into(),
            show: String::new(),
        }]
    );
}

#[test]
fn private_chat_without_target_preserves_the_draft() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::ChatChannel(ChatChannel::Private));
    reduce(
        &mut model,
        UiEvent::ChatDraftChanged("不能丢失的草稿".into()),
    );

    // Act
    let actions = reduce(&mut model, UiEvent::ChatSubmit("不能丢失的草稿".into()));

    // Assert
    assert!(actions.is_empty());
    assert_eq!(model.chat_draft, "不能丢失的草稿");
    assert_eq!(model.chat_notice.as_deref(), Some("没有私聊对象"));
}

#[test]
fn selected_channel_and_visible_channel_filters_are_independent() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::ChatChannel(ChatChannel::Team));

    // Act
    reduce(&mut model, UiEvent::ChatChannelFilter(3));

    // Assert
    assert_eq!(model.chat_channel, ChatChannel::Team);
    assert!(!model.chat_channel_enabled[3]);
    assert!(model.chat_channel_enabled[0]);
}

#[test]
fn channel_menu_switch_toggles_the_filter_without_a_notice() {
    // Arrange
    let mut model = UiModel::default();

    // Act: Channel.cpp:49-60 only toggles m_Switch[i].
    reduce(&mut model, UiEvent::ChatChannelSwitch(1));

    // Assert
    assert!(!model.chat_channel_enabled[1]);
    assert_eq!(model.chat_notice, None);
}

#[test]
fn clearing_the_chat_keeps_the_gm_banner() {
    // Arrange
    let mut world = WorldSnapshot::default();
    std::sync::Arc::make_mut(&mut world.chat_log).push(ChatLine {
        channel: xlqy_core::chat_channel::GM,
        from: String::new(),
        to: String::new(),
        text: "公告".into(),
        ..Default::default()
    });

    // Act: Status.cpp:22-26 clears only the chat and system lists.
    apply_optimistic_world_event(&mut world, &UiEvent::ChatClearConfirmed);

    // Assert
    assert_eq!(world.chat_log.len(), 1);
    assert_eq!(world.chat_log[0].text, "公告");
}

#[test]
fn chat_focus_is_typed_state_for_enter_and_tab_semantics() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    reduce(&mut model, UiEvent::ChatFocus(ChatFocus::Draft));

    // Assert
    assert_eq!(model.chat_focus, ChatFocus::Draft);
    assert!(reduce(&mut model, UiEvent::ChatFocus(ChatFocus::Target)).is_empty());
    assert_eq!(model.chat_focus, ChatFocus::Target);
}

#[test]
fn draft_is_typed_state_and_submit_clears_it() {
    let mut model = UiModel::default();
    assert!(reduce(&mut model, UiEvent::ChatDraftChanged("未发送".into())).is_empty());
    assert_eq!(model.chat_draft, "未发送");

    let draft = model.chat_draft.clone();
    let sent = reduce(&mut model, UiEvent::ChatSubmit(draft));
    assert_eq!(sent.len(), 1);
    assert!(model.chat_draft.is_empty());
    assert!(reduce(&mut model, UiEvent::ChatSubmit("  ".into())).is_empty());
}

#[test]
fn source_color_menu_is_local_and_scoped_per_channel() {
    let mut model = UiModel::default();
    assert_eq!(model.chat_colors, [19, 13, 7, 6, 5, 8]);
    reduce(&mut model, UiEvent::ChatChannel(ChatChannel::World));
    for index in 0..28 {
        reduce(&mut model, UiEvent::ChatColorMenu);
        assert!(model.chat_color_menu_open);
        reduce(&mut model, UiEvent::ChatColorSelected(index));
        assert!(!model.chat_color_menu_open);
        assert_eq!(model.chat_colors[0], index);
    }
    reduce(&mut model, UiEvent::ChatChannel(ChatChannel::Private));
    reduce(&mut model, UiEvent::ChatColorSelected(8));
    assert_eq!(model.chat_colors[0], 27);
    assert_eq!(model.chat_colors[5], 8);
}


#[test]
fn clear_chat_requires_source_confirmation() {
    let mut model = UiModel::default();
    let mut world = WorldSnapshot::default();
    std::sync::Arc::make_mut(&mut world.chat_log).push(ChatLine {
        channel: 2,
        from: "甲".into(),
        to: String::new(),
        text: "消息".into(),
        ..Default::default()
    });
    let request = UiEvent::ChatClearRequested;
    apply_optimistic_world_event(&mut world, &request);
    reduce(&mut model, request);
    assert!(model.chat_clear_confirmation);
    assert_eq!(world.chat_log.len(), 1);
    let cancel = UiEvent::ChatClearCancelled;
    apply_optimistic_world_event(&mut world, &cancel);
    reduce(&mut model, cancel);
    assert!(!model.chat_clear_confirmation);
    assert_eq!(world.chat_log.len(), 1);
    reduce(&mut model, UiEvent::ChatClearRequested);
    let confirm = UiEvent::ChatClearConfirmed;
    apply_optimistic_world_event(&mut world, &confirm);
    reduce(&mut model, confirm);
    assert!(world.chat_log.is_empty());
}

#[test]
fn selecting_a_muted_channel_reopens_it_and_logs_the_source_message() {
    // Arrange
    let mut model = UiModel::default();
    model.chat_channel_enabled[0] = false;

    // Act
    reduce(&mut model, UiEvent::ChatChannel(ChatChannel::World));

    // Assert
    assert_eq!(model.chat_channel, ChatChannel::World);
    assert!(model.chat_channel_enabled[0]);
    assert_eq!(model.chat_notice.as_deref(), Some("你打开了公聊"));
}

#[test]
fn selecting_an_open_channel_logs_nothing() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    reduce(&mut model, UiEvent::ChatChannel(ChatChannel::Team));

    // Assert
    assert_eq!(model.chat_channel, ChatChannel::Team);
    assert!(model.chat_notice.is_none());
}

#[test]
fn alt_seven_reopens_the_system_log_without_changing_the_send_channel() {
    // Arrange
    let mut model = UiModel::default();
    model.chat_channel_enabled[6] = false;

    // Act
    reduce(&mut model, UiEvent::ChatSystemChannel);

    // Assert
    assert!(model.chat_channel_enabled[6]);
    assert_eq!(model.chat_channel, ChatChannel::Near);
    assert_eq!(model.chat_notice.as_deref(), Some("你打开了系聊"));
}

#[test]
fn right_click_channel_filter_logs_closing_and_opening() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    reduce(&mut model, UiEvent::ChatChannelFilter(4));

    // Assert
    assert!(!model.chat_channel_enabled[4]);
    assert_eq!(model.chat_notice.as_deref(), Some("你关闭了派聊"));
}

#[test]
fn sending_again_within_two_seconds_is_refused_and_keeps_the_draft() {
    // Arrange
    let mut model = UiModel::default();
    model.clock_ms = 10_000;
    reduce(&mut model, UiEvent::ChatSubmit("你好".into()));
    model.clock_ms = 11_999;
    model.chat_draft = "另一句话".into();

    // Act
    let actions = reduce(&mut model, UiEvent::ChatSubmit("另一句话".into()));

    // Assert
    assert!(actions.is_empty());
    assert_eq!(model.chat_draft, "另一句话");
    assert_eq!(model.chat_notice.as_deref(), Some("发言间隔时间太短"));
}

#[test]
fn the_send_outcome_tells_a_taken_line_from_a_refused_one() {
    // Arrange
    let mut model = UiModel::default();
    model.clock_ms = 10_000;

    // Act
    reduce(&mut model, UiEvent::ChatSubmit("你好".into()));
    let taken = model.chat_send.clone();
    reduce(&mut model, UiEvent::ChatSubmit("另一句话".into()));
    let refused = model.chat_send.clone();

    // Assert
    assert_eq!((taken.serial, taken.refusal), (1, None));
    assert_eq!(refused.serial, 2);
    assert_eq!(refused.refusal.as_deref(), Some("发言间隔时间太短"));
}

#[test]
fn guild_channel_is_exempt_from_the_send_interval() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::ChatChannel(ChatChannel::Guild));
    reduce(&mut model, UiEvent::ChatSubmit("帮派一".into()));
    model.clock_ms = 500;

    // Act
    let actions = reduce(&mut model, UiEvent::ChatSubmit("帮派二".into()));

    // Assert
    assert_eq!(actions.len(), 1);
}

#[test]
fn similar_text_within_sixty_seconds_is_refused_on_public_channels() {
    // Arrange
    let mut model = UiModel::default();
    model.clock_ms = 10_000;
    reduce(&mut model, UiEvent::ChatSubmit("出售极品装备".into()));
    model.clock_ms = 69_999;

    // Act
    let actions = reduce(&mut model, UiEvent::ChatSubmit("出售极品装备啦".into()));

    // Assert
    assert!(actions.is_empty());
    assert_eq!(
        model.chat_notice.as_deref(),
        Some("请不要在短时间内说相同的话")
    );
}

#[test]
fn similar_text_after_sixty_seconds_is_sent() {
    // Arrange
    let mut model = UiModel::default();
    model.clock_ms = 10_000;
    reduce(&mut model, UiEvent::ChatSubmit("出售极品装备".into()));
    model.clock_ms = 70_000;

    // Act
    let actions = reduce(&mut model, UiEvent::ChatSubmit("出售极品装备".into()));

    // Assert
    assert_eq!(actions.len(), 1);
}

#[test]
fn opening_the_chat_menu_closes_an_open_player_menu() {
    // Arrange
    let mut model = UiModel::default();
    reduce(
        &mut model,
        UiEvent::PlayerMenuOpened(xlqy_core::PlayerMenu {
            source: xlqy_core::PlayerMenuSource::TeamHud { member_index: 1 },
            name: "队员乙".into(),
            anchor: [600, 60],
        }),
    );

    // Act
    reduce(
        &mut model,
        UiEvent::ChatPlayerMenuOpened {
            name: "社交乙".into(),
            x: 120,
            y: 430,
        },
    );

    // Assert
    assert_eq!(model.player_menu, None);
    assert_eq!(model.chat_player_menu.as_deref(), Some("社交乙"));
}

#[test]
fn chat_menu_labels_follow_source_order_with_the_new_ones_last() {
    // Arrange + Act
    let labels: Vec<_> = ChatPlayerAction::ALL.iter().map(|a| a.label()).collect();

    // Assert
    assert_eq!(labels, ["私聊", "好友", "屏蔽", "组队", "申请", "入帮", "@TA"]);
}

#[test]
fn the_overview_gives_back_the_channel_from_before_the_private_tab() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::ChatChannel(ChatChannel::World));
    reduce(&mut model, UiEvent::ChatTab(ChatTab::Team));
    reduce(&mut model, UiEvent::ChatTab(ChatTab::Private));

    // Act
    reduce(&mut model, UiEvent::ChatTab(ChatTab::Overview));

    // Assert
    assert_eq!(model.chat_channel, ChatChannel::World);
}

#[test]
fn a_channel_chosen_on_a_tab_stays_on_the_overview() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::ChatTab(ChatTab::Private));
    reduce(&mut model, UiEvent::ChatChannel(ChatChannel::Guild));

    // Act
    reduce(&mut model, UiEvent::ChatTab(ChatTab::Overview));

    // Assert
    assert_eq!(model.chat_channel, ChatChannel::Guild);
}
