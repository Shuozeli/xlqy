//! 社交三窗：组队(Team.cpp) / 好友(Friend.cpp) / 交易(Trade.cpp)。
//! ViewState + 动作 ServerAction，全结构化断言。
mod common;
use common::sim;
use xlqy_core::{
    FriendRow, FriendTab, ModalOwner, ModalView, ServerPromptView, TeamApplication, TeamExpMode,
    TeamInvitation, TeamItemMode, TradeInvitation, WindowId,
};

// ── 组队 ──
#[test]
fn team_lists_members_and_leader() {
    let mut s = sim();
    s.dispatch("open:组队");
    let t = s.view().team.unwrap();
    assert!(t.is_leader, "我是队长");
    assert_eq!(t.exp_mode, TeamExpMode::Exclusive);
    assert_eq!(t.item_mode, TeamItemMode::RoundRobin);
    assert!(t.nearby.iter().any(|player| player.name == "风清扬"));
    assert_eq!(t.members.len(), 2);
    assert_eq!(t.members[0].name, "测试侠客");
    assert!(t.members[0].is_leader);
    assert_eq!(t.members[1].hp, [800, 900]);
}

#[test]
fn team_actions_target_selected_or_global() {
    let mut s = sim();
    s.dispatch("open:组队");
    s.dispatch("teamrow:1"); // 选中 风清扬
    s.clear_sent();
    s.dispatch("team:踢出"); // Kick → 针对选中 idx=1
    s.dispatch("team:离队"); // Leave → 无目标 idx=0
    assert_eq!(s.verbs_sent(), vec!["kick", "leaveteam"]);
    let acts = s.actions_sent();
    let xlqy_core::ServerAction::Act { idx, .. } = &acts[0] else {
        panic!("team action must use the routed action boundary")
    };
    assert_eq!(*idx, 1, "踢出针对选中队员");
    let xlqy_core::ServerAction::Act { idx, .. } = &acts[1] else {
        panic!("team action must use the routed action boundary")
    };
    assert_eq!(*idx, 0, "离队无目标");
}

#[test]
fn every_source_team_control_and_distribution_option_is_typed() {
    let mut s = sim();
    s.dispatch("open:组队");
    s.dispatch("teamrow:1");
    s.dispatch("nearrow:1");
    s.clear_sent();
    for command in [
        "team:新建",
        "team:踢出",
        "team:移交",
        "team:离队",
        "team:邀请",
        "team:属性",
        "team:坐标",
        "team:装备",
        "teamexp:0",
        "teamexp:1",
        "teamitem:0",
        "teamitem:1",
        "teamitem:2",
    ] {
        s.dispatch(command);
    }
    assert_eq!(
        s.verbs_sent(),
        vec![
            "newteam",
            "kick",
            "transferleader",
            "leaveteam",
            "teaminvite",
            "teaminspectattributes",
            "teamlocate",
            "teaminspectequipment",
            "teamexpmode",
            "teamexpmode",
            "teamitemmode",
            "teamitemmode",
            "teamitemmode",
        ]
    );
}

#[test]
fn team_invitation_prompt_accepts_and_rejects_with_typed_identity() {
    let mut s = sim();
    s.backend.world.pending_team_invitations = vec![TeamInvitation {
        leader: "队长甲".into(),
    }];
    assert_eq!(
        s.view().server_prompt,
        Some(ServerPromptView::TeamInvitation {
            leader: "队长甲".into()
        })
    );
    s.dispatch("teaminvite:accept:队长甲");
    s.dispatch("teaminvite:reject:队长甲");
    assert_eq!(s.verbs_sent(), vec!["teamaccept", "teamreject"]);
}

#[test]
fn team_application_prompt_accepts_and_rejects_with_typed_identity() {
    // Arrange
    let mut s = sim();
    s.backend.world.pending_team_applications = vec![TeamApplication {
        applicant: "申请人甲".into(),
    }];

    // Act / Assert
    assert_eq!(
        s.view().server_prompt,
        Some(ServerPromptView::TeamApplication {
            applicant: "申请人甲".into(),
        })
    );
    s.dispatch("teamapply:队长甲");
    s.dispatch("teamapplication:accept:申请人甲");
    s.dispatch("teamapplication:reject:申请人甲");
    assert_eq!(
        s.verbs_sent(),
        vec![
            "teamapply",
            "teamapplicationaccept",
            "teamapplicationreject"
        ]
    );
}

// ── 好友 (3 tab + 看好友 + 添加/删除 modal) ──
#[test]
fn friend_tabs_switch_lists() {
    let mut s = sim();
    s.dispatch("open:好友");
    let f = s.view().friend.unwrap();
    assert_eq!(f.tabs, vec!["好友", "仇人", "屏蔽"]);
    assert_eq!(f.entries.len(), 2); // 好友
    assert_eq!(f.entries[0].name, "任盈盈");
    assert!(f.entries[0].online);
    // 切到仇人
    s.dispatch("friendtab:1");
    let f = s.view().friend.unwrap();
    assert_eq!(f.tab, FriendTab::Enemies);
    assert_eq!(f.entries[0].name, "左冷禅");
    // 切到屏蔽
    s.dispatch("friendtab:2");
    assert_eq!(s.view().friend.unwrap().entries[0].name, "广告号");
}

#[test]
fn friend_list_matches_source_online_grouping_and_preserves_source_identity() {
    let mut s = sim();
    s.backend.world.friends = vec![
        FriendRow {
            name: "离线甲".into(),
            ..Default::default()
        },
        FriendRow {
            name: "在线乙".into(),
            online: true,
            ..Default::default()
        },
        FriendRow {
            name: "在线丙".into(),
            online: true,
            unread: true,
            ..Default::default()
        },
        FriendRow {
            name: "离线丁".into(),
            ..Default::default()
        },
    ];
    s.dispatch("open:好友");
    let entries = s.view().friend.unwrap().entries;
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        vec!["在线丙", "在线乙", "离线甲", "离线丁"]
    );
    assert_eq!(entries[0].source_index, 2);
    assert!(entries[0].unread);

    s.dispatch("friendinspect:2");
    let xlqy_core::ServerAction::Act { arg, .. } = &s.actions_sent()[0] else {
        panic!("friend inspection must cross the typed action boundary")
    };
    assert_eq!(
        arg, "在线丙",
        "render regrouping must not address the wrong friend"
    );
}

#[test]
fn friend_scroll_and_tab_switch_follow_km_ui_list_box_reset_contract() {
    let mut s = sim();
    s.backend.world.friends = (0..24)
        .map(|index| FriendRow {
            name: format!("好友{index:02}"),
            ..Default::default()
        })
        .collect();
    s.dispatch("open:好友");
    s.dispatch("friendscroll:19");
    s.dispatch("friendrow:21");
    let friend = s.view().friend.unwrap();
    assert_eq!(friend.scroll_start, 19);
    assert_eq!(friend.total_entries, 24);
    assert_eq!(friend.selected, 21);

    s.dispatch("friendtab:1");
    let friend = s.view().friend.unwrap();
    assert_eq!(friend.scroll_start, 0);
    assert_eq!(friend.selected, 0);
}

#[test]
fn friend_name_input_keeps_source_two_to_fourteen_byte_contract() {
    // Friend.cpp:46 `strlen(Buf) < 2` counts GBK bytes: one CJK character passes.
    let mut s = sim();
    s.dispatch("open:好友");
    s.dispatch("friendadd");
    s.dispatch("modalinput:a");
    assert!(
        s.view().modal.is_some(),
        "one-byte name keeps input open"
    );
    assert!(s.actions_sent().is_empty());

    s.dispatch("modalinput:甲");
    assert!(s.view().modal.is_none());
    assert_eq!(s.verbs_sent(), vec!["friendadd"]);
}

#[test]
fn clicking_offline_friend_shows_inline_favor_only() {
    let mut s = sim();
    s.dispatch("open:好友");
    s.dispatch("friendrow:1"); // 岳灵珊 离线
    let f = s.view().friend.unwrap();
    assert!(f.entries[1].selected);
    assert_eq!(f.favor, Some(45), "离线 → 仅 inline 好感");
    assert!(s.actions_sent().is_empty(), "离线不发服务器、不开窗");
    assert!(s.view().user_data.is_none());
}

#[test]
fn seeing_online_friend_opens_userdata_window() {
    let mut s = sim();
    s.dispatch("open:好友");
    s.dispatch("friendinspect:0"); // 任盈盈 在线
    assert_eq!(s.verbs_sent(), vec!["seefriend"], "看好友拉资料");
    assert!(s.view().windows_open.contains(&WindowId::UserData));
    let u = s.view().user_data.expect("用户资料窗");
    assert_eq!(u.name, "任盈盈");
    assert_eq!(u.favor, 80);
    assert_eq!(u.level, 18);
    assert_eq!(u.fame, 1200);
    assert_eq!(u.partner, "令狐冲");
    assert_eq!(u.prof, "儒家");
    assert_eq!(u.guild, "日月神教");
    assert_eq!(u.relation, "好友");
    assert_eq!(u.location, "洛阳城");
}

#[test]
fn add_friend_opens_input_modal_then_submits() {
    let mut s = sim();
    s.dispatch("open:好友");
    s.dispatch("friendadd");
    // 弹输入框 modal, 未发服务器
    let v = s.view();
    assert_eq!(
        v.modal,
        Some(ModalView::Input {
            owner: ModalOwner::Shared,
            prompt: "输入名称：".into(),
            draft: String::new(),
            money: false,
        })
    );
    assert!(s.actions_sent().is_empty());
    // 提交名字 → 发 friendadd + 关 modal
    s.dispatch("modalinput:令狐冲");
    assert_eq!(s.verbs_sent(), vec!["friendadd"]);
    let xlqy_core::ServerAction::Act { arg, .. } = &s.actions_sent()[0] else {
        panic!("friend action must use the routed action boundary")
    };
    assert_eq!(arg, "令狐冲");
    assert!(s.view().modal.is_none(), "提交后 modal 关闭");
}

#[test]
fn friend_name_draft_is_capped_at_fourteen_gbk_bytes() {
    // Arrange: Friend.cpp:92 opens the box with a 14-byte limit.
    let mut s = sim();
    s.dispatch("open:好友");
    s.dispatch("friendadd");

    // Act
    xlqy_core::reduce(
        &mut s.model,
        xlqy_core::UiEvent::ModalDraftChanged("一二三四五六七八".into()),
    );

    // Assert
    assert_eq!(s.model.modal_draft, "一二三四五六七");
}

#[test]
fn a_friend_name_over_fourteen_gbk_bytes_keeps_the_prompt() {
    // Arrange
    let mut s = sim();
    s.dispatch("open:好友");
    s.dispatch("friendadd");

    // Act
    s.dispatch("modalinput:一二三四五六七八");

    // Assert
    assert!(s.actions_sent().is_empty());
    assert!(s.view().modal.is_some());
}

#[test]
fn shared_source_add_button_routes_by_active_relationship_tab() {
    let mut s = sim();
    s.dispatch("open:好友");

    s.dispatch("friendtab:1");
    s.dispatch("friendadd");
    s.dispatch("modalinput:江湖仇敌");
    assert_eq!(s.verbs_sent(), vec!["enemyadd"]);

    s.clear_sent();
    s.dispatch("friendtab:2");
    s.dispatch("friendadd");
    s.dispatch("modalinput:聒噪玩家");
    assert_eq!(s.verbs_sent(), vec!["blockadd"]);
}

#[test]
fn friend_invitation_prompt_accepts_and_rejects_with_typed_identity() {
    let mut s = sim();
    s.backend.world.pending_friend_invitations = vec![xlqy_core::FriendInvitation {
        requester: "令狐冲".into(),
    }];
    assert_eq!(
        s.view().server_prompt,
        Some(ServerPromptView::FriendInvitation {
            requester: "令狐冲".into(),
        })
    );
    s.dispatch("friendinvite:reject:令狐冲");
    assert_eq!(s.verbs_sent(), vec!["friendreject"]);
    s.clear_sent();
    s.dispatch("friendinvite:accept:令狐冲");
    assert_eq!(s.verbs_sent(), vec!["friendaccept"]);
}

#[test]
fn delete_friend_confirms_then_fires() {
    let mut s = sim();
    s.dispatch("open:好友");
    s.dispatch("friendrow:1"); // 岳灵珊
    s.clear_sent();
    s.dispatch("frienddel");
    // 好友 tab → 先弹确认框, 未发删除
    assert_eq!(
        s.view().modal,
        Some(ModalView::Confirm {
            owner: ModalOwner::Shared,
            // Friend.cpp:104 names the selected friend.
            msg: "确定删除好友<color=0,255,0>岳灵珊</color>吗？".into()
        })
    );
    assert!(s.verbs_sent().is_empty());
    // 确定 → 发 frienddel idx=1 + 关 modal
    s.dispatch("modalok");
    assert_eq!(s.verbs_sent(), vec!["frienddel"]);
    let xlqy_core::ServerAction::Act { idx, .. } = &s.actions_sent()[0] else {
        panic!("friend action must use the routed action boundary")
    };
    assert_eq!(*idx, 1);
    assert!(s.view().modal.is_none());
}

#[test]
fn a_confirmed_friend_deletion_names_the_friend_it_asked_about() {
    // Arrange: the list is re-sorted while the question is open.
    let friend = |name: &str| FriendRow {
        name: name.into(),
        ..Default::default()
    };
    let mut world = xlqy_core::WorldSnapshot {
        friends: vec![friend("甲"), friend("乙")],
        ..Default::default()
    };
    let mut model = xlqy_core::UiModel::default();
    xlqy_core::reduce(&mut model, xlqy_core::UiEvent::SelectFriend(1));
    xlqy_core::reduce_with_world(&mut model, xlqy_core::UiEvent::FriendDelete, &world);
    world.friends.reverse();

    // Act
    let sent = xlqy_core::reduce_with_world(&mut model, xlqy_core::UiEvent::ModalConfirm, &world);

    // Assert
    let [xlqy_core::ServerAction::Act { verb, arg, .. }] = sent.as_slice() else {
        panic!("one deletion expected, got {sent:?}")
    };
    assert_eq!((verb.as_str(), arg.as_str()), ("frienddel", "乙"));
}

#[test]
fn delete_enemy_is_direct_no_confirm() {
    let mut s = sim();
    s.dispatch("open:好友");
    s.dispatch("friendtab:1"); // 仇人
    s.dispatch("friendrow:0");
    s.clear_sent();
    s.dispatch("frienddel");
    // 仇人 tab 直接删, 无 modal
    assert!(s.view().modal.is_none());
    assert_eq!(s.verbs_sent(), vec!["enemydel"]);
}

#[test]
fn modal_cancel_dismisses_without_action() {
    let mut s = sim();
    s.dispatch("open:好友");
    s.dispatch("friendrow:0");
    s.clear_sent();
    s.dispatch("frienddel");
    assert!(s.view().modal.is_some());
    s.dispatch("modalcancel");
    assert!(s.view().modal.is_none());
    assert!(s.verbs_sent().is_empty(), "取消不发任何动作");
}

// ── 交易 ──
#[test]
fn trade_shows_both_sides() {
    let mut s = sim();
    s.dispatch("open:交易");
    let t = s.view().trade.unwrap();
    assert_eq!(t.partner, "风清扬");
    assert_eq!(t.mine.gold, 100);
    assert!(!t.mine.locked);
    assert_eq!(t.mine.items[0].as_ref().unwrap().name, "玄铁剑");
    assert_eq!(t.theirs.gold, 500);
    assert!(t.theirs.locked, "对方已锁定");
    assert_eq!(t.theirs.items[0].as_ref().unwrap().name, "回城符");
}

#[test]
fn trade_buttons_send_actions() {
    let mut s = sim();
    s.dispatch("open:交易");
    s.dispatch("trade:锁定");
    s.dispatch("trade:交易");
    s.dispatch("trade:取消");
    assert_eq!(s.verbs_sent(), vec!["tradelock", "tradeok", "tradecancel"]);
}

#[test]
fn trade_invitation_prompt_accepts_and_rejects_with_typed_identity() {
    let mut s = sim();
    s.backend.world.pending_trade_invitations = vec![TradeInvitation {
        requester_id: "entity/player/trader".into(),
        requester_name: "商人乙".into(),
    }];
    assert_eq!(
        s.view().server_prompt,
        Some(ServerPromptView::TradeInvitation {
            requester_name: "商人乙".into()
        })
    );
    s.dispatch("tradeinvite:accept:商人乙");
    s.dispatch("tradeinvite:reject:商人乙");
    assert_eq!(s.verbs_sent(), vec!["tradeaccept", "tradedecline"]);
}

#[test]
fn the_prompt_shows_the_oldest_request_and_then_the_next() {
    // Arrange
    let mut s = sim();
    let applicant = |name: &str| TeamApplication {
        applicant: name.into(),
    };
    s.backend.world.pending_team_applications = vec![applicant("甲"), applicant("乙")];
    let prompt = |name: &str| {
        Some(ServerPromptView::TeamApplication {
            applicant: name.into(),
        })
    };

    // Act
    let first = s.view().server_prompt;
    s.backend.world.pending_team_applications.remove(0);
    let next = s.view().server_prompt;

    // Assert
    assert_eq!([first, next], [prompt("甲"), prompt("乙")]);
}
