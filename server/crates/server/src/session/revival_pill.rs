use anyhow::Result;
use xlqy3_shared::models::PlayerState;

use crate::world::SessionVisibility;

pub(super) fn run_source_revival_pill_script_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    visibility: &SessionVisibility,
) -> Result<crate::task_ir::DialogueAdvance> {
    const SCRIPT_ID: &str = "task/特殊道具/还魂丹.txt";

    let script = world
        .data
        .task_ir
        .as_ref()
        .and_then(|catalogue| catalogue.script(SCRIPT_ID))
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("source revival pill script is unavailable"))?;
    let mut dialogue = crate::task_ir::TaskDialogueSession::new(
        &script,
        xlqy3_shared::tr!("revive/还魂丹").into(),
        player,
    )?;
    let mut online_players = world.source_connection_snapshot();
    online_players.attach_client_visibility(visibility, player);
    if let Some(client_variables) = world.client_script_variables.get(&player.name).cloned() {
        dialogue.apply_connection_client_variables(&client_variables);
    }
    if let Some(screen_fade) = world
        .owners
        .linked
        .get(&player.name)
        .map(|active| active.screen_fade.clone())
    {
        dialogue.apply_connection_screen_fade(&screen_fade);
    }
    if let Some(selection) = world
        .owners
        .linked
        .get(&player.name)
        .map(|active| active.dialogue_selection)
    {
        dialogue.apply_connection_compact_selection(selection);
    }
    let crate::world::World {
        data: game_data,
        maps,
        source_drops,
        source_death_scripts,
        ..
    } = &mut *world;
    let crate::world::GameData {
        task_ir,
        task_objectives,
        items,
        crafting,
        skills,
        source_portals,
        passability,
        source_flowers,
        ..
    } = &**game_data;
    let advance = dialogue.start_with_authoritative_world_runtime(
        player,
        task_objectives,
        items,
        crafting,
        skills,
        task_ir
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?,
        &online_players,
        maps,
        source_portals,
        passability,
        source_drops,
        source_flowers,
        source_death_scripts,
    )?;
    anyhow::ensure!(
        advance.complete,
        "source revival pill yielded an unexpected dialogue node"
    );
    anyhow::ensure!(
        !advance.effects.travel_changed,
        "source revival pill attempted to travel"
    );
    Ok(advance)
}

/// UserData 关系 (GameClient UserDataLog.cpp:181-194): the partner shows
/// 配偶/情侣; every other friend reads `关系` with default "无", a key the
/// source never writes.
pub(super) fn friend_profile_relation(player: &PlayerState, name: &str) -> String {
    if player.partner == name {
        if player.married {
            xlqy3_shared::tr!("配偶")
        } else {
            xlqy3_shared::tr!("情侣")
        }
    } else {
        xlqy3_shared::tr!("无")
    }
    .to_string()
}
