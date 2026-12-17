//! Session side of `assistant::default_attack`: when the default attack
//! skills are loaded, and what the player's client is told.
use super::outgoing::Outgoing;
use super::Out;
use crate::assistant::default_attack::{self, Loaded, Moment};
use crate::assistant::{Config, Phase, Runtime};
use crate::world::World;
use xlqy3_shared::models::{
    C2sMsg, EntityKind, PlayerState, S2cMsg, ASSISTANT_CONFIG_SCHEMA_VERSION,
};

/// Load the defaults for a start which would otherwise be accepted, and move
/// the command to the new configuration revision, so that the client which
/// pressed the button needs no second try.
pub(super) fn before_start(
    msg: &mut C2sMsg,
    player: &mut PlayerState,
    runtime: &Runtime,
    world: &mut World,
) -> Option<Loaded> {
    let C2sMsg::AssistantStart {
        expected_runtime_revision,
        expected_config_revision,
        ..
    } = msg
    else {
        return None;
    };
    let profile = &player.assistant_profile;
    let startable = !player.dead
        && !runtime.run_checkbox_checked
        && matches!(runtime.phase, Phase::Idle | Phase::Exchanging)
        && profile.schema_version == ASSISTANT_CONFIG_SCHEMA_VERSION
        && *expected_config_revision == profile.config_revision
        && *expected_runtime_revision == runtime.revision
        && Config::try_from(&profile.config).is_ok();
    if !startable {
        return None;
    }
    let has_living_companions = world.maps.get(&player.map).is_some_and(|map| {
        map.npcs.iter().any(|npc| {
            npc.owner_name == player.name
                && matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
                && npc.is_alive()
        })
    });
    let loaded = load(
        player,
        world,
        Moment::Start {
            has_living_companions,
        },
    )?;
    *expected_config_revision = player.assistant_profile.config_revision;
    Some(loaded)
}

/// One source callback of a running assistant.
pub(super) fn while_running(player: &mut PlayerState, world: &mut World) -> Option<Loaded> {
    if player.dead {
        return None;
    }
    let runtime = world.assistant_runtimes.get_mut(&player.name)?;
    if matches!(runtime.phase, Phase::Idle | Phase::Exchanging) {
        return None;
    }
    let missing = default_attack::needed(player, &world.data.skills, Moment::Running);
    if !runtime.attack_stays_missing(missing) {
        return None;
    }
    let loaded = load(player, world, Moment::Running)?;
    let applied = Config::try_from(&player.assistant_profile.config).and_then(|config| {
        world
            .assistant_runtimes
            .get_mut(&player.name)
            .map_or(Ok(()), |runtime| runtime.update_config(config).map(drop))
    });
    if let Err(error) = applied {
        tracing::error!(player = %player.name, ?error, "default attack skills");
    }
    Some(loaded)
}

fn load(player: &mut PlayerState, world: &mut World, moment: Moment) -> Option<Loaded> {
    let loaded = default_attack::load(player, &world.data.skills, moment)?;
    if let Some(online) = world.online.get_mut(&player.name) {
        online.quick_skill_ids = player.quick_skill_ids.clone();
        online.assistant_profile = player.assistant_profile.clone();
    }
    tracing::info!(player = %player.name, skills = ?loaded.skill_names, "assistant default attack skills");
    Some(loaded)
}

/// The bar, the settings (like a save from another window) and one line.
pub(super) fn announce(writer: &mut Out, player: &PlayerState, loaded: &Loaded, now_ms: u64) {
    writer.push(Outgoing::Message(S2cMsg::SkillList {
        skills: player.skills.clone().into_inner(),
        quick_skill_ids: player.quick_skill_ids.to_vec(),
    }));
    if loaded.config_changed {
        writer.push(Outgoing::Message(S2cMsg::AssistantConfigChanged {
            config_revision: player.assistant_profile.config_revision,
            config_version: player.assistant_profile.schema_version,
            validated_config: player.assistant_profile.config.clone(),
            changed_at_server_ms: now_ms,
        }));
    }
    writer.push(Outgoing::Message(S2cMsg::Chat {
        channel: xlqy3_shared::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text: xlqy3_shared::tr!(
            "仙侣助手没有可用的攻击技能，已自动加载：{}",
            loaded.skill_names.join("、")
        ),
    }));
}

#[cfg(test)]
mod tests;
