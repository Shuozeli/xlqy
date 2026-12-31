//! What a login reads once, after its baseline: what the last restart did to
//! the player, the team, where the living bosses stand, and the next restart.

use xlqy3_shared::chat_channel::system_text;
use xlqy3_shared::models::{PlayerState, S2cMsg, VendingCommand};

use crate::session::world_job::{run, with_player};
use crate::session::{projection, vending_result, PlayerStatePublication};
use crate::world::team_projection::team_line;
use crate::world::{player_entity_id, SharedWorld, World};

pub(super) async fn messages(world: &SharedWorld, player: &mut PlayerState) -> Vec<S2cMsg> {
    run(world, player, |world, name| {
        let mut messages = with_player(world, name, |world, player| {
            let mut messages = returned_fee(world, player);
            messages.extend(reopened_stall(world, player));
            messages
        });
        messages.extend(team_line(world, name).map(system_text));
        messages.extend(world.v3.living_boss_lines().into_iter().map(system_text));
        messages.extend(world.restart_notice());
        messages
    })
    .await
}

fn returned_fee(world: &mut World, player: &mut PlayerState) -> Vec<S2cMsg> {
    let Some(text) = world.return_run_fee(player) else {
        return Vec::new();
    };
    vec![projection::inventory_update(player), system_text(text)]
}

fn reopened_stall(world: &mut World, player: &mut PlayerState) -> Vec<S2cMsg> {
    let before = player.clone();
    if !world.open_stall_again(player) {
        return Vec::new();
    }
    let seller = player_entity_id(&player.name);
    let start = VendingCommand::Start;
    let open = vending_result(player, start, true, "", &seller, 0, "", 0, 0, 0);
    PlayerStatePublication {
        player: player.clone(),
    }
    .publish_in(&before, world);
    let text = xlqy3_shared::tr!("服务器更新好了，你的摊位已经重新摆上");
    vec![
        open,
        projection::state_update_with(player, &world.data),
        system_text(text),
    ]
}
