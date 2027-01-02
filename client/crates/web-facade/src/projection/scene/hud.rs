//! The scene's HUD lists: learned skills (live cooldown), the quick bar,
//! quick items, buffs and the renderer's effect cues.

use xlqy_core::world::WorldSnapshot;

use super::{clamp_u32, SceneBuffView, SceneFxView, SceneQuickItemView, SceneSkillView};
use crate::WebClient;

pub(in crate::projection) fn skills(
    client: &WebClient,
    world: &WorldSnapshot,
) -> Vec<SceneSkillView> {
    let clock = client.game().hero().clock();
    world
        .skills
        .iter()
        .map(|skill| {
            let definition = world
                .skill_defs
                .iter()
                .find(|d| d.skill_id == skill.skill_id);
            let cost = xlqy_movement::cast::learned_level(world, &skill.skill_id);
            let remaining = clock.remaining_ms(&skill.skill_id, client.now_ms);
            SceneSkillView {
                id: skill.skill_id.clone(),
                name: client.display_names().display(&skill.name).to_owned(),
                level: clamp_u32(skill.level),
                cooldown: u32::try_from(remaining.div_ceil(1_000)).unwrap_or(u32::MAX),
                mana_cost: cost.map_or(0, |level| clamp_u32(level.mana)),
                offensive: definition.is_some_and(|d| d.automation.function.is_offensive()),
                passive: definition.is_some_and(|d| {
                    d.automation.activation == xlqy_core::world::SkillActivation::Passive
                }),
                quick_slot: world
                    .quick_skill_ids
                    .iter()
                    .position(|id| id == &skill.skill_id)
                    .map_or(0, |index| (index + 1) as u8),
                pick_refusal: crate::game::quick_bar_refusal(world, &skill.skill_id)
                    .unwrap_or_default()
                    .to_owned(),
            }
        })
        .collect()
}

pub(super) fn quick_items(client: &WebClient, world: &WorldSnapshot) -> Vec<SceneQuickItemView> {
    world
        .quick_items
        .iter()
        .filter(|item| !item.name.is_empty())
        .map(|item| SceneQuickItemView {
            slot: item.i.clamp(0, 255) as u8,
            name: client.display_names().display(&item.name).to_owned(),
            icon_id: super::super::item_icon_id(&item.icon),
            quantity: clamp_u32(item.qty.max(1)),
        })
        .collect()
}

pub(super) fn buffs(client: &WebClient, world: &WorldSnapshot) -> Vec<SceneBuffView> {
    world
        .status_effects
        .iter()
        .map(|buff| SceneBuffView {
            name: client.display_names().display(&buff.effect_id).to_owned(),
            level: buff.level,
            remaining_seconds: buff.remaining_seconds,
            hint: buff.hint.join(" · "),
        })
        .collect()
}

pub(super) fn fx(client: &WebClient) -> Vec<SceneFxView> {
    client
        .game()
        .scene()
        .fx()
        .map(|event| SceneFxView {
            seq: event.seq,
            kind: event.kind,
            actor_id: event.actor_id.clone(),
            target_id: event.target_id.clone(),
            x: event.x,
            y: event.y,
            skill_id: event.skill_id.clone(),
        })
        .collect()
}
