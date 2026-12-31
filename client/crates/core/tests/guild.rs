mod common;

use common::world;
use xlqy_core::{
    reduce, GuildInvitation, GuildMember, GuildNotice, GuildSnap, ModalOwner, ModalView, Sim,
    UiEvent, WindowId,
};

fn guild_sim() -> Sim {
    let mut world = world();
    world.guild = GuildSnap {
        name: "青云会".into(),
        master: "测试侠客".into(),
        level: 3,
        exp: 120,
        fame: 88,
        money: 50_000,
        member_count: 2,
        members: vec![
            GuildMember {
                name: "测试侠客".into(),
                rank: "帮主".into(),
                title: "开山祖师".into(),
                level: 90,
                online: true,
                contribution: 88,
                ..Default::default()
            },
            GuildMember {
                name: "风清扬".into(),
                rank: "帮众".into(),
                title: "长老".into(),
                level: 80,
                online: false,
                ..Default::default()
            },
        ],
        notices: vec![GuildNotice {
            id: 7,
            author: "测试侠客".into(),
            text: "今晚集合".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    Sim::new(world)
}

#[test]
fn guild_view_projects_authoritative_summary_and_members() {
    let mut sim = guild_sim();
    sim.dispatch("open:帮派");
    let view = sim.view();
    assert!(view.windows_open.contains(&WindowId::Guild));
    let guild = view.guild.expect("guild window");
    assert!(guild.joined);
    assert_eq!(guild.name, "青云会");
    assert_eq!(guild.master, "测试侠客");
    assert_eq!(guild.member_count, 2);
    assert_eq!(guild.members.len(), 2);
    assert!(guild.members[0].online);
    assert_eq!(guild.members[0].contribution, 88);
    assert!(!guild.members[1].online);
    assert_eq!(guild.notices[0].text, "今晚集合");
}

#[test]
fn all_source_guild_actions_are_typed_and_open_the_source_prompt() {
    for (command, expected) in [
        ("guild:notice", "帮派公告："),
        ("guild:rank", "输入帮派职位："),
        ("guild:title", "输入帮派称号："),
        ("guild:kick", "输入开除理由："),
        ("guild:leave", "输入退帮理由："),
        ("guild:transfer", "输入传位原因："),
        ("guild:donate", "输入帮费数量："),
    ] {
        let mut sim = guild_sim();
        assert!(sim.dispatch(command), "typed command {command}");
        assert_eq!(
            sim.view().modal,
            Some(ModalView::Input {
                owner: ModalOwner::Guild,
                prompt: expected.into(),
                draft: String::new(),
                money: false,
            })
        );
        assert!(sim.actions_sent().is_empty());
    }

    // 删除公告 has no popup: Menpai.cpp OnButton1Click -> DeleteGroupMessage.
    let mut sim = guild_sim();
    assert!(sim.dispatch("guild:delnotice"));
    assert_eq!(sim.view().modal, None);
    assert_eq!(sim.actions_sent().len(), 1);
}

#[test]
fn guild_member_selection_is_local_typed_state() {
    let mut sim = guild_sim();
    sim.dispatch("open:帮派");
    sim.dispatch("guildrow:1");
    assert_eq!(sim.model.win(WindowId::Guild).unwrap().selected, 1);
    assert!(sim.actions_sent().is_empty());
}

#[test]
fn guild_modal_submission_preserves_the_selected_row() {
    let mut sim = guild_sim();
    sim.dispatch("open:帮派");
    sim.dispatch("guildrow:1");
    sim.dispatch("guild:rank");
    sim.dispatch("modalinput:长老");
    assert_eq!(
        sim.actions_sent(),
        &[xlqy_core::ServerAction::Act {
            verb: "guild-rank-assign".into(),
            arg: "长老".into(),
            idx: 1,
        }]
    );
}

#[test]
fn guild_modal_draft_is_typed_state_and_clears_after_submit() {
    let mut sim = guild_sim();
    sim.dispatch("open:帮派");
    sim.dispatch("guild:notice");
    reduce(
        &mut sim.model,
        UiEvent::ModalDraftChanged("今晚九点集合".into()),
    );
    assert_eq!(
        sim.view().modal,
        Some(ModalView::Input {
            owner: ModalOwner::Guild,
            prompt: "帮派公告：".into(),
            draft: "今晚九点集合".into(),
            money: false,
        })
    );
    reduce(&mut sim.model, UiEvent::ModalInput("今晚九点集合".into()));
    assert!(sim.model.modal_draft.is_empty());
    assert!(sim.model.modal.is_none());
}

#[test]
fn invitation_decision_is_a_typed_server_action() {
    let mut sim = guild_sim();
    sim.backend.world.guild.pending_invitations = vec![GuildInvitation {
        request_id: 9,
        guild_name: "青云会".into(),
        inviter: "测试侠客".into(),
        ..Default::default()
    }];
    sim.dispatch_event(xlqy_core::UiEvent::GuildInvitationDecision {
        guild_name: "青云会".into(),
        accept: true,
    });
    assert_eq!(
        sim.actions_sent(),
        &[xlqy_core::ServerAction::Act {
            verb: "guild-invitation-accept".into(),
            arg: "青云会".into(),
            idx: 0,
        }]
    );
}

#[test]
fn server_prompt_is_global_and_does_not_open_the_guild_window() {
    let mut sim = guild_sim();
    sim.backend.world.guild.pending_invitations = vec![GuildInvitation {
        request_id: 9,
        guild_name: "青云会".into(),
        inviter: "测试侠客".into(),
        ..Default::default()
    }];
    assert!(sim.model.win(WindowId::Guild).is_none());
    assert_eq!(
        sim.view().server_prompt,
        Some(xlqy_core::ServerPromptView::GuildInvitation {
            guild_name: "青云会".into(),
            inviter: "测试侠客".into(),
        })
    );
}

#[test]
fn server_deadline_expires_only_elapsed_guild_capabilities() {
    let mut sim = guild_sim();
    sim.backend.world.guild.pending_invitations = vec![GuildInvitation {
        request_id: 9,
        guild_name: "青云会".into(),
        inviter: "测试侠客".into(),
        expires_at_unix_ms: 60_000,
        guild_revision: 3,
    }];
    sim.backend
        .world
        .guild
        .pending_applications
        .push(xlqy_core::GuildApplication {
            request_id: 10,
            guild_name: "青云会".into(),
            applicant: "甲".into(),
            applicant_level: 90,
            expires_at_unix_ms: 59_999,
        });
    sim.backend
        .world
        .guild
        .pending_applications
        .push(xlqy_core::GuildApplication {
            request_id: 11,
            guild_name: "青云会".into(),
            applicant: "乙".into(),
            applicant_level: 90,
            expires_at_unix_ms: 60_001,
        });

    assert!(sim.backend.world.guild.expire_capabilities_at(60_000));
    assert!(sim.backend.world.guild.pending_invitations.is_empty());
    assert_eq!(
        sim.backend.world.guild.pending_applications[0].applicant,
        "乙"
    );
    assert!(!sim.backend.world.guild.expire_capabilities_at(60_000));
}
