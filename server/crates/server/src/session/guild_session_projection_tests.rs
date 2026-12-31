use super::{apply_private_session_message_to_player, empty_guild_info};
use xlqy3_shared::models::{GuildMemberView, PlayerState, S2cMsg};

#[test]
fn typed_guild_info_updates_and_clears_the_session_owned_player() {
    let mut player = PlayerState {
        name: "成员".into(),
        guild_name: "旧帮".into(),
        guild_place: "旧职位".into(),
        ..PlayerState::default()
    };
    let joined = S2cMsg::GuildInfo {
        revision: 1,
        scope: xlqy3_shared::models::GuildViewScope::Own,
        name: "新帮".into(),
        master: "掌门".into(),
        level: 1,
        exp: 0,
        fame: 0,
        money: 0,
        members: vec![GuildMemberView {
            name: "成员".into(),
            rank: "长老".into(),
            title: "护法".into(),
            level: 42,
            online: true,
            contribution: 7,
            online_client: Default::default(),
        }],
        notices: Vec::new(),
    };
    assert!(apply_private_session_message_to_player(
        &mut player,
        &joined
    ));
    assert_eq!(player.guild_name, "新帮");
    assert_eq!(player.guild_place, "长老");

    assert!(apply_private_session_message_to_player(
        &mut player,
        &empty_guild_info()
    ));
    assert!(player.guild_name.is_empty());
    assert!(player.guild_place.is_empty());
}
