//! 好友 / 队伍 / 帮派 / 交易 intents and projections (typed server state fed
//! through the world store; FlatBuffers decoding is covered by the wire).

use xlqy_app::{ClientCommand, GuildDecision, TeamCommand};
use xlqy_core::world::{
    GuildMember, GuildSnap, ItemInstance, TeamMember, TeamSnap, TradeInvitation, TradeSideSnap,
    TradeSnap,
};
use xlqy_core::{OnlineClient, TradeIntent};
use xlqy_wire::S2cKind;

use super::*;
use crate::game::{GuildAction, SocialAction, TradeAction};
use crate::GameEvent;

fn social(client: &mut WebClient, action: SocialAction) -> Vec<Vec<u8>> {
    game(client, GameEvent::Social(action));
    drain(client)
}

fn sent(command: ClientCommand) -> Vec<Vec<u8>> {
    vec![xlqy_wire::encode_client_command(&command)]
}

fn view(client: &WebClient) -> crate::projection::SocialView {
    crate::projection::project_app(client).play.unwrap().social
}

fn team() -> S2cKind {
    let member = |name: &str, leader: bool, client: OnlineClient| TeamMember {
        name: name.into(),
        level: 30,
        is_leader: leader,
        online_client: client,
        ..Default::default()
    };
    S2cKind::TeamUpdate {
        team: TeamSnap {
            leader: "网页角色".into(),
            is_leader: true,
            members: vec![
                member("网页角色", true, OnlineClient::Web),
                member("客户端队友", false, OnlineClient::Desktop),
            ],
            ..Default::default()
        },
        userdata: None,
    }
}

fn guild() -> S2cKind {
    let member = |name: &str, online: bool, client: OnlineClient| GuildMember {
        name: name.into(),
        rank: "帮众".into(),
        level: 40,
        online,
        online_client: client,
        ..Default::default()
    };
    S2cKind::GuildInfo(GuildSnap {
        revision: 9,
        name: "逍遥帮".into(),
        master: "帮主甲".into(),
        members: vec![
            member("帮主甲", true, OnlineClient::Desktop),
            member("网页帮众", true, OnlineClient::Web),
            member("离线帮众", false, OnlineClient::Unknown),
        ],
        ..Default::default()
    })
}

#[test]
fn team_members_show_their_client_and_the_leader() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.receive_frame(team());

    // Assert
    let team = view(&client).team;
    assert!(team.in_team && team.is_leader);
    assert_eq!(
        (
            team.members[0].presence.as_str(),
            team.members[0].note.as_str()
        ),
        ("网页端在线", "队长")
    );
    assert_eq!(team.members[1].presence, "客户端在线");
}

#[test]
fn kick_resolves_the_member_name_from_the_row() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.receive_frame(team());

    // Act
    let frames = social(&mut client, SocialAction::TeamKick { member: 1 });

    // Assert
    assert_eq!(
        frames,
        sent(ClientCommand::Team(TeamCommand::Kick {
            target: "客户端队友".into()
        }))
    );
}

#[test]
fn accepting_a_team_invitation_names_the_leader() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.receive_frame(S2cKind::TeamInvitation {
        leader: "队长乙".into(),
        active: true,
    });

    // Act
    let frames = social(
        &mut client,
        SocialAction::TeamDecision {
            leader: "队长乙".into(),
            accept: true,
        },
    );

    // Assert
    assert_eq!(view(&client).team.invitations, ["队长乙"]);
    assert_eq!(
        frames,
        sent(ClientCommand::Team(TeamCommand::Accept {
            leader: "队长乙".into()
        }))
    );
}

#[test]
fn the_answer_is_for_the_player_shown_not_for_the_first_or_last_one() {
    // Arrange
    let mut client = in_world(&[], &[]);
    for name in ["商人甲", "商人乙", "商人丙"] {
        client.receive_frame(S2cKind::TradeInvitation(TradeInvitation {
            requester_id: format!("entity/player/{name}"),
            requester_name: name.into(),
        }));
    }
    let decision = |requester: &str| {
        SocialAction::Trade(TradeAction::Decision {
            requester: requester.into(),
            accept: true,
        })
    };

    // Act
    let frames = social(&mut client, decision("商人乙"));
    let unknown = social(&mut client, decision("商人丁"));

    // Assert
    assert_eq!(
        view(&client).trade.invitations,
        ["商人甲", "商人乙", "商人丙"]
    );
    assert_eq!(
        frames,
        sent(ClientCommand::TradeInvitationDecision {
            partner_name: "商人乙".into(),
            accept: true,
        })
    );
    assert!(unknown.is_empty());
}

#[test]
fn a_decision_without_a_pending_request_is_a_notice() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    let frames = social(
        &mut client,
        SocialAction::FriendDecision {
            requester: "好友丙".into(),
            accept: true,
        },
    );

    // Assert
    assert!(frames.is_empty());
    assert_eq!(notices(&client), ["没有待处理的好友请求"]);
}

#[test]
fn friend_add_and_invite_send_the_typed_commands() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    let add = social(
        &mut client,
        SocialAction::FriendAdd {
            name: " 好友丙 ".into(),
        },
    );
    let invite = social(
        &mut client,
        SocialAction::TeamInvite {
            name: "好友丙".into(),
        },
    );

    // Assert
    assert_eq!(
        add,
        sent(ClientCommand::FriendAdd {
            name: "好友丙".into()
        })
    );
    assert_eq!(
        invite,
        sent(ClientCommand::Team(TeamCommand::Invite {
            target: "好友丙".into()
        }))
    );
}

#[test]
fn guild_members_show_presence_rank_and_info() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.receive_frame(guild());

    // Assert
    let guild = view(&client).guild;
    assert!(guild.joined);
    assert_eq!(guild.info[0].value, "帮主甲");
    let presence: Vec<&str> = guild.members.iter().map(|m| m.presence.as_str()).collect();
    assert_eq!(presence, ["客户端在线", "网页端在线", "离线"]);
    assert_eq!(guild.members[0].note, "帮众");
}

#[test]
fn guild_kick_uses_the_guild_revision_and_the_member_row() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.receive_frame(guild());

    // Act
    let frames = social(
        &mut client,
        SocialAction::Guild(GuildAction::Kick {
            member: 2,
            reason: "长期离线".into(),
        }),
    );

    // Assert
    assert_eq!(
        frames,
        sent(ClientCommand::GuildKick {
            client_request_id: 1,
            expected_revision: 9,
            target: "离线帮众".into(),
            reason: "长期离线".into(),
        })
    );
}

#[test]
fn guild_leave_requires_a_reason() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.receive_frame(guild());

    // Act
    let frames = social(
        &mut client,
        SocialAction::Guild(GuildAction::Leave { reason: " ".into() }),
    );

    // Assert
    assert!(frames.is_empty());
    assert_eq!(notices(&client), ["请填写原因"]);
}

#[test]
fn guild_invitation_answer_uses_the_invitation_revision() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.receive_frame(S2cKind::GuildInvitation(
        xlqy_core::world::GuildInvitation {
            request_id: 4,
            guild_name: "逍遥帮".into(),
            inviter: "帮主甲".into(),
            expires_at_unix_ms: 0,
            guild_revision: 12,
        },
    ));

    // Act
    let frames = social(
        &mut client,
        SocialAction::Guild(GuildAction::InvitationDecision {
            guild_name: "逍遥帮".into(),
            accept: true,
        }),
    );

    // Assert
    assert_eq!(view(&client).guild.invitations, ["逍遥帮"]);
    assert_eq!(
        frames,
        sent(ClientCommand::GuildInvitationDecision {
            client_request_id: xlqy_core::open_requests::guild_decision_id(1, "逍遥帮"),
            expected_revision: 12,
            guild_name: "逍遥帮".into(),
            decision: GuildDecision::Accept,
        })
    );
}

#[test]
fn trade_answer_names_the_requester() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.receive_frame(S2cKind::TradeInvitation(TradeInvitation {
        requester_id: "player-9".into(),
        requester_name: "商人丁".into(),
    }));

    // Act
    let frames = social(
        &mut client,
        SocialAction::Trade(TradeAction::Decision {
            requester: "商人丁".into(),
            accept: true,
        }),
    );

    // Assert
    assert_eq!(view(&client).trade.invitations, ["商人丁"]);
    assert_eq!(
        frames,
        sent(ClientCommand::TradeInvitationDecision {
            partner_name: "商人丁".into(),
            accept: true,
        })
    );
}

#[test]
fn offering_an_item_uses_the_first_free_offer_slot() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.receive_frame(S2cKind::TradeState(TradeSnap {
        partner: "商人丁".into(),
        mine: TradeSideSnap {
            items: vec![ItemInstance {
                i: 0,
                name: "铁剑".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        ..Default::default()
    }));

    // Act
    let frames = social(
        &mut client,
        SocialAction::Trade(TradeAction::OfferItem { bag_slot: 5 }),
    );

    // Assert
    let trade = view(&client).trade;
    assert!(trade.active);
    assert_eq!(trade.mine.items[0].name, "铁剑");
    assert_eq!(
        frames,
        sent(ClientCommand::Trade {
            intent: TradeIntent::AddItem {
                bag_slot: 5,
                offer_slot: 1
            }
        })
    );
}

#[test]
fn offering_without_a_trade_is_refused() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    let frames = social(
        &mut client,
        SocialAction::Trade(TradeAction::OfferItem { bag_slot: 0 }),
    );

    // Assert
    assert!(frames.is_empty());
    assert_eq!(notices(&client), ["没有正在进行的交易"]);
}

#[test]
fn lock_and_gold_are_trade_intents() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    let gold = social(
        &mut client,
        SocialAction::Trade(TradeAction::Gold { gold: 500 }),
    );
    let lock = social(&mut client, SocialAction::Trade(TradeAction::Lock));

    // Assert
    assert_eq!(
        gold,
        sent(ClientCommand::Trade {
            intent: TradeIntent::SetGold { gold: 500 }
        })
    );
    assert_eq!(
        lock,
        sent(ClientCommand::Trade {
            intent: TradeIntent::Lock
        })
    );
}
