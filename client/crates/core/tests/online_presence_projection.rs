//! 客户端在线 / 网页端在线 projected beside friends, guild and team members.
mod common;

use common::sim;
use xlqy_core::{FriendRow, GuildMember, OnlineClient, TeamMember};

#[test]
fn friend_entries_project_the_online_client_and_keep_offline_friends_plain() {
    // Arrange
    let mut s = sim();
    s.backend.world.friends = vec![
        FriendRow {
            name: "桌面友".into(),
            online: true,
            online_client: OnlineClient::Desktop,
            ..Default::default()
        },
        FriendRow {
            name: "网页友".into(),
            online: true,
            online_client: OnlineClient::Web,
            ..Default::default()
        },
        FriendRow {
            name: "离线友".into(),
            online_client: OnlineClient::Web,
            ..Default::default()
        },
    ];
    s.dispatch("open:好友");

    // Act
    let entries = s.view().friend.expect("friend window").entries;

    // Assert
    let presence = |name: &str| {
        entries
            .iter()
            .find(|entry| entry.name == name)
            .expect("friend entry")
            .presence
    };
    assert_eq!(presence("桌面友"), Some("客户端在线"));
    assert_eq!(presence("网页友"), Some("网页端在线"));
    assert_eq!(presence("离线友"), None);
}

#[test]
fn guild_members_project_the_online_client_parallel_to_members() {
    // Arrange
    let mut s = sim();
    s.backend.world.guild.name = "青云会".into();
    s.backend.world.guild.members = vec![
        GuildMember {
            name: "桌面帮众".into(),
            online: true,
            online_client: OnlineClient::Desktop,
            ..Default::default()
        },
        GuildMember {
            name: "网页帮众".into(),
            online: true,
            online_client: OnlineClient::Web,
            ..Default::default()
        },
        GuildMember {
            name: "离线帮众".into(),
            online_client: OnlineClient::Desktop,
            ..Default::default()
        },
    ];
    s.dispatch("open:帮派");

    // Act
    let guild = s.view().guild.expect("guild window");

    // Assert
    assert_eq!(guild.member_presence.len(), guild.members.len());
    assert_eq!(
        guild.member_presence,
        vec![Some("客户端在线"), Some("网页端在线"), None]
    );
}

#[test]
fn team_members_project_the_online_client() {
    // Arrange
    let mut s = sim();
    s.backend.world.team.members = vec![
        TeamMember {
            name: "桌面队友".into(),
            online_client: OnlineClient::Desktop,
            ..Default::default()
        },
        TeamMember {
            name: "网页队友".into(),
            online_client: OnlineClient::Web,
            ..Default::default()
        },
    ];
    s.dispatch("open:组队");

    // Act
    let members = s.view().team.expect("team window").members;

    // Assert
    assert_eq!(
        members
            .iter()
            .map(|member| member.presence)
            .collect::<Vec<_>>(),
        vec![Some("客户端在线"), Some("网页端在线")]
    );
}

#[test]
fn a_team_member_waiting_for_a_reconnect_reads_offline() {
    // Arrange: the server sends no client kind for an absent member.
    let kinds = [OnlineClient::Desktop, OnlineClient::Web, OnlineClient::Unknown];

    // Act
    let shown = kinds.map(xlqy_core::team_presence);

    // Assert
    assert_eq!(shown, [Some("客户端在线"), Some("网页端在线"), Some("离线")]);
}
