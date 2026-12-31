//! Client-side source social log lines that the original client derived from
//! a state change rather than receiving as text:
//! - Team.cpp `RecvTeamInfo` (386-423): 本队经验/物品分配模式 on the team
//!   channel from 组队消息 whenever a mode differs, including create/join.
//! - GameMain.cpp `RecvSpcFriend` (1428-1452): 好友『X』上线了/下线了 when a
//!   listed friend's online flag flips. The 好友上下线提示 option filters it
//!   at display time.

use crate::proto::wrapper::xlqy3::proto::SystemKind;
use crate::S2cKind;
use xlqy_core::{chat_channel, ChatLine, FriendRow, SystemLineKind, TeamExpMode, TeamItemMode, TeamSnap, WorldSnapshot};

/// One `S2cChat` frame as a line; `item_receipt` tags the RecvSpcGetItem
/// line that the 物品提示 option gates.
pub(crate) fn from_wire(message: crate::proto::wrapper::xlqy3::proto::S2cChat<'_>) -> ChatLine {
    ChatLine {
        channel: message.channel().0,
        from: message.from().unwrap_or_default().to_owned(),
        to: message.to().unwrap_or_default().to_owned(),
        text: message.text().unwrap_or_default().to_owned(),
        item_receipt: message.item_receipt(),
        system_kind: system_kind(message.system_kind()),
        shown: crate::decode::shown_item(message).map(std::sync::Arc::new),
        ..Default::default()
    }
}

fn system_kind(kind: SystemKind) -> SystemLineKind {
    match kind {
        SystemKind::Announcement => SystemLineKind::Announcement,
        SystemKind::Refusal => SystemLineKind::Refusal,
        SystemKind::Gain => SystemLineKind::Gain,
        SystemKind::Assistant => SystemLineKind::Assistant,
        SystemKind::Social => SystemLineKind::Social,
        SystemKind::Celebration => SystemLineKind::Celebration,
        _ => SystemLineKind::Other,
    }
}

/// `KmChatLog` and `KmSystemLog` each keep at most 1000 lines.
pub(crate) fn push_line(world: &mut WorldSnapshot, line: ChatLine) {
    xlqy_core::chat_route::push_capped_line(std::sync::Arc::make_mut(&mut world.chat_log), line);
}

/// The state an event's log lines are derived from, captured before the
/// event is applied.
pub(crate) struct SocialBefore {
    team_modes: Option<(TeamExpMode, TeamItemMode)>,
    friends: Vec<(String, bool)>,
}

impl SocialBefore {
    pub(crate) fn capture(world: &WorldSnapshot, event: &S2cKind) -> Option<Self> {
        matches!(event, S2cKind::TeamUpdate { .. } | S2cKind::FriendList(_)).then(|| Self {
            team_modes: (!world.team.members.is_empty())
                .then_some((world.team.exp_mode, world.team.item_mode)),
            friends: world
                .friends
                .iter()
                .map(|friend| (friend.name.clone(), friend.online))
                .collect(),
        })
    }

    pub(crate) fn record(self, world: &mut WorldSnapshot, event: &S2cKind) -> bool {
        let lines = match event {
            S2cKind::TeamUpdate { team, .. } => self.team_mode_lines(team),
            S2cKind::FriendList(friends) => self.friend_presence_lines(friends),
            _ => Vec::new(),
        };
        let changed = !lines.is_empty();
        for line in lines {
            push_line(world, line);
        }
        changed
    }

    fn team_mode_lines(&self, team: &TeamSnap) -> Vec<ChatLine> {
        if team.members.is_empty() {
            return Vec::new();
        }
        let line = |text: String| ChatLine {
            channel: chat_channel::TEAM,
            from: xlqy_core::tr!("组队消息").into(),
            to: String::new(),
            text,
            ..Default::default()
        };
        let mut lines = Vec::new();
        if self.team_modes.map(|modes| modes.0) != Some(team.exp_mode) {
            let mode = match team.exp_mode {
                TeamExpMode::Exclusive => xlqy_core::tr!("独享"),
                TeamExpMode::Shared => xlqy_core::tr!("共享"),
            };
            lines.push(line(xlqy_core::tr!("本队经验分配模式为〖{}〗", mode)));
        }
        if self.team_modes.map(|modes| modes.1) != Some(team.item_mode) {
            let mode = match team.item_mode {
                TeamItemMode::Personal => xlqy_core::tr!("个人"),
                TeamItemMode::Free => xlqy_core::tr!("自由"),
                TeamItemMode::RoundRobin => xlqy_core::tr!("轮流"),
            };
            lines.push(line(xlqy_core::tr!("本队物品分配模式为〖{}〗", mode)));
        }
        lines
    }

    fn friend_presence_lines(&self, friends: &[FriendRow]) -> Vec<ChatLine> {
        friends
            .iter()
            .filter_map(|friend| {
                let (_, was_online) = self.friends.iter().find(|(name, _)| *name == friend.name)?;
                let text = match (*was_online, friend.online) {
                    (false, true) => xlqy_core::tr!("好友『{}』上线了", friend.name),
                    (true, false) => xlqy_core::tr!("好友『{}』下线了", friend.name),
                    _ => return None,
                };
                Some(ChatLine {
                    channel: chat_channel::SYSTEM,
                    text,
                    system_kind: SystemLineKind::Social,
                    ..Default::default()
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlqy_core::TeamMember;

    fn team(exp_mode: TeamExpMode, item_mode: TeamItemMode) -> TeamSnap {
        TeamSnap {
            leader: "队长".into(),
            exp_mode,
            item_mode,
            members: vec![TeamMember {
                name: "队长".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn texts(world: &WorldSnapshot) -> Vec<(u8, String)> {
        world
            .chat_log
            .iter()
            .map(|line| (line.channel, line.text.clone()))
            .collect()
    }

    fn apply(world: &mut WorldSnapshot, event: S2cKind) {
        crate::decode::apply_s2c_to_world(world, &event);
    }

    #[test]
    fn joining_a_team_logs_both_distribution_modes_on_the_team_channel() {
        // Arrange
        let mut world = WorldSnapshot::default();
        let event = S2cKind::TeamUpdate {
            team: team(TeamExpMode::Shared, TeamItemMode::RoundRobin),
            userdata: None,
        };

        // Act
        apply(&mut world, event);

        // Assert
        assert_eq!(
            texts(&world),
            vec![
                (chat_channel::TEAM, "本队经验分配模式为〖共享〗".to_string()),
                (chat_channel::TEAM, "本队物品分配模式为〖轮流〗".to_string()),
            ]
        );
        assert_eq!(world.chat_log[0].from, "组队消息");
    }

    #[test]
    fn a_roster_refresh_with_unchanged_modes_logs_nothing_and_a_change_logs_one_line() {
        // Arrange
        let mut world = WorldSnapshot {
            team: team(TeamExpMode::Exclusive, TeamItemMode::Personal),
            ..Default::default()
        };

        // Act
        apply(
            &mut world,
            S2cKind::TeamUpdate {
                team: team(TeamExpMode::Exclusive, TeamItemMode::Personal),
                userdata: None,
            },
        );
        apply(
            &mut world,
            S2cKind::TeamUpdate {
                team: team(TeamExpMode::Exclusive, TeamItemMode::Free),
                userdata: None,
            },
        );

        // Assert
        assert_eq!(
            texts(&world),
            vec![(chat_channel::TEAM, "本队物品分配模式为〖自由〗".to_string())]
        );
    }

    #[test]
    fn a_refused_guild_command_logs_its_reason_in_the_system_log() {
        // Arrange
        let mut world = WorldSnapshot::default();
        let refusal = xlqy_core::world::GuildCommandResult {
            client_request_id: 7,
            operation: xlqy_core::world::GuildOperation::Apply,
            ok: false,
            reason: "你没有收人的权限".into(),
            guild_revision: 0,
        };

        // Act
        apply(&mut world, S2cKind::GuildCommandResult(refusal));

        // Assert
        assert_eq!(
            texts(&world),
            vec![(chat_channel::SYSTEM, "你没有收人的权限".to_string())]
        );
    }

    #[test]
    fn a_listed_friend_flipping_online_logs_presence_but_a_new_row_does_not() {
        // Arrange
        let row = |name: &str, online: bool| FriendRow {
            name: name.into(),
            online,
            ..Default::default()
        };
        let mut world = WorldSnapshot {
            friends: vec![row("甲", false), row("乙", true)],
            ..Default::default()
        };

        // Act
        apply(
            &mut world,
            S2cKind::FriendList(vec![row("甲", true), row("乙", false), row("丙", true)]),
        );

        // Assert
        assert_eq!(
            texts(&world),
            vec![
                (chat_channel::SYSTEM, "好友『甲』上线了".to_string()),
                (chat_channel::SYSTEM, "好友『乙』下线了".to_string()),
            ]
        );
    }
}
