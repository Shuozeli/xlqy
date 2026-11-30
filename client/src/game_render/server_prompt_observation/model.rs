#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind")]
pub(in crate::game_render) enum Report<'a> {
    #[serde(rename = "team-invitation")]
    TeamInvitation { actor: &'a str },
    #[serde(rename = "team-application")]
    TeamApplication { actor: &'a str },
    #[serde(rename = "friend-invitation")]
    FriendInvitation { actor: &'a str },
    #[serde(rename = "trade-invitation")]
    TradeInvitation { actor: &'a str },
    #[serde(rename = "guild-invitation")]
    GuildInvitation { guild_name: &'a str, actor: &'a str },
    #[serde(rename = "guild-application")]
    GuildApplication { actor: &'a str },
}
