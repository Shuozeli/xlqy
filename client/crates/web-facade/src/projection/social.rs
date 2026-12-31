//! 队伍 / 帮派 / 交易 / 附近玩家 projections with 客户端在线/网页端在线.

use xlqy_core::nearby_players;
use xlqy_core::world::{TradeSideSnap, WorldSnapshot};
use xlqy_core::OnlineClient;

use super::social_model::{
    GuildView, PersonRowView, SocialView, TeamView, TradeSideView, TradeView,
};
use super::StatRowView;

fn level(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(0)
}

fn presence(client: OnlineClient, online: bool) -> String {
    client.indicator(online).unwrap_or(xlqy_core::tr!("离线")).to_owned()
}

fn team(world: &WorldSnapshot) -> TeamView {
    let team = &world.team;
    TeamView {
        in_team: !team.members.is_empty(),
        is_leader: team.is_leader,
        members: team
            .members
            .iter()
            .map(|member| PersonRowView {
                name: member.name.clone(),
                level: level(member.level),
                presence: xlqy_core::view::team_presence(member.online_client)
                    .unwrap_or_default()
                    .to_owned(),
                note: if member.is_leader { xlqy_core::tr!("队长") } else { "" }.into(),
            })
            .collect(),
        invitations: world
            .pending_team_invitations
            .iter()
            .map(|invitation| invitation.leader.clone())
            .collect(),
        applications: world
            .pending_team_applications
            .iter()
            .map(|application| application.applicant.clone())
            .collect(),
    }
}

fn guild(world: &WorldSnapshot) -> GuildView {
    let guild = &world.guild;
    let row = |label: &str, value: String| StatRowView {
        label: label.into(),
        value,
    };
    let joined = !guild.name.is_empty();
    GuildView {
        joined,
        name: guild.name.clone(),
        info: if joined {
            vec![
                row(xlqy_core::tr!("帮主"), guild.master.clone()),
                row(xlqy_core::tr!("等级"), guild.level.to_string()),
                row(xlqy_core::tr!("声望"), guild.fame.to_string()),
                row(xlqy_core::tr!("帮费"), guild.money.to_string()),
                row(
                    xlqy_core::tr!("人数"),
                    guild
                        .member_count
                        .max(guild.members.len() as i64)
                        .to_string(),
                ),
            ]
        } else {
            Vec::new()
        },
        members: guild
            .members
            .iter()
            .map(|member| PersonRowView {
                name: member.name.clone(),
                level: level(member.level),
                presence: presence(member.online_client, member.online),
                note: [member.rank.as_str(), member.title.as_str()]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join("·"),
            })
            .collect(),
        notices: guild
            .notices
            .iter()
            .map(|notice| format!("{}：{}", notice.author, notice.text))
            .collect(),
        invitations: guild
            .pending_invitations
            .iter()
            .map(|invitation| invitation.guild_name.clone())
            .collect(),
        applications: guild
            .pending_applications
            .iter()
            .map(|application| application.applicant.clone())
            .collect(),
        result: guild
            .last_command_result
            .as_ref()
            .map_or_else(String::new, |result| {
                match (result.ok, result.reason.is_empty()) {
                    (true, _) => xlqy_core::tr!("操作成功").into(),
                    (false, true) => xlqy_core::tr!("操作失败").into(),
                    (false, false) => xlqy_core::tr!("操作失败：{}", result.reason),
                }
            }),
    }
}

fn side(side: &TradeSideSnap, world: &WorldSnapshot) -> TradeSideView {
    TradeSideView {
        gold: side.gold.to_string(),
        locked: side.locked,
        confirmed: side.confirmed,
        items: super::items::slots(&side.items, world, &Default::default()),
    }
}

fn trade(world: &WorldSnapshot) -> TradeView {
    let trade = &world.trade;
    TradeView {
        active: !trade.partner.is_empty(),
        partner: trade.partner.clone(),
        mine: side(&trade.mine, world),
        theirs: side(&trade.theirs, world),
        reason: trade.reason.clone(),
        invitations: world
            .pending_trade_invitations
            .iter()
            .map(|invitation| invitation.requester_name.clone())
            .collect(),
    }
}

pub fn project_social(world: &WorldSnapshot) -> SocialView {
    SocialView {
        friend_requests: world
            .pending_friend_invitations
            .iter()
            .map(|invitation| invitation.requester.clone())
            .collect(),
        team: team(world),
        guild: guild(world),
        trade: trade(world),
        nearby_players: nearby_players(world)
            .into_iter()
            .map(|player| PersonRowView {
                // Same `[切磋]` / `[仇杀]` suffix as the desktop name tag.
                name: world
                    .entities
                    .iter()
                    .find(|entity| entity.id == player.id)
                    .map_or_else(
                        || player.name.clone(),
                        |entity| xlqy_core::pk_mode::name_with_mode(&player.name, entity.pk),
                    ),
                level: level(player.level),
                presence: String::new(),
                note: player.prof,
            })
            .collect(),
    }
}
