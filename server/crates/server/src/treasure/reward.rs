use anyhow::{anyhow, ensure, Result};
use rand::Rng;
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::policy::{authorize, Target};
use crate::{
    items::ItemCatalogue,
    loot::SourceDropCatalogue,
    skills::SkillCatalogue,
    task_ir::{DialogueAdvance, TaskDialogueSession, TaskIrCatalogue},
    task_objectives::TaskObjectiveCatalogue,
};

pub(crate) struct Catalogues<'a> {
    pub items: &'a ItemCatalogue,
    pub skills: &'a SkillCatalogue,
    pub objectives: &'a TaskObjectiveCatalogue,
    pub scripts: &'a TaskIrCatalogue,
    pub drops: &'a SourceDropCatalogue,
}

/// No input state is mutated. The session must revalidate the live NPC, commit
/// the returned player and close that NPC atomically before publishing rewards.
pub(crate) struct StagedOpening {
    pub player: PlayerState,
    pub drops: SourceDropCatalogue,
    pub floor_items: Vec<ItemSlot>,
    pub advance: DialogueAdvance,
}

pub(crate) fn stage<R: Rng>(
    player: &PlayerState,
    target: &Target<'_>,
    min_drop_count: u8,
    max_drop_count: u8,
    catalogues: Catalogues<'_>,
    today: i32,
    rng: &mut R,
) -> Result<StagedOpening> {
    let authorized = authorize(player, target, today).map_err(|message| anyhow!(message))?;
    if target.name == super::lost_chest::LOST_CHEST_NAME {
        return super::lost_chest::stage_lost_chest(player, &authorized, catalogues, today, rng);
    }
    let script_id = xlqy3_shared::tr!("task\\宝箱\\{}.txt", target.name);
    let script = catalogues
        .scripts
        .script(&script_id)
        .ok_or_else(|| anyhow!("宝箱奖励脚本缺失：{}", target.name))?;
    let mut next = player.clone();
    next.inventory.normalize_source_item_order();
    let item = next.inventory.bag[authorized.key_slot]
        .as_mut()
        .expect("validated key");
    item.quantity -= 1;
    if item.quantity == 0 {
        let id = item.source_instance_id;
        next.inventory.bag[authorized.key_slot] = None;
        next.inventory.note_source_item_removed(id);
    }

    // Source ordering: consume key, NpcDropItem, then the dedicated reward VM.
    // The caller owns floor placement/party ownership and publication; no
    // generic combat drops or level-derived approximate chest_drop shortcut.
    let mut drops = catalogues.drops.clone();
    let mut floor_items = Vec::new();
    let mut error = None;
    drops.roll_treasure_with(
        target.name,
        min_drop_count,
        max_drop_count,
        rng,
        |drop, rng| match catalogues.items.new_npc_drop_slot(
            &drop.item_name,
            target.source_class,
            crate::items::SourceNpcDropKind::Specific,
            rng,
        ) {
            Ok(item) => floor_items.push(item),
            Err(failure) => error = Some(failure),
        },
    );
    if let Some(error) = error {
        return Err(error);
    }
    let mut dialogue = TaskDialogueSession::new_treasure_script(script, target.name, &next)?;
    let advance = dialogue.start_with_runtime(
        &mut next,
        catalogues.objectives,
        catalogues.items,
        catalogues.skills,
        catalogues.scripts,
    )?;
    ensure!(
        advance.complete
            && advance.world_actions.iter().all(|action| matches!(
                action,
                crate::task_ir::TaskWorldAction::WorldMessage { .. }
                    | crate::task_ir::TaskWorldAction::ActorEffect(_)
            ))
            && advance.database_actions.is_empty()
            && advance.presentation_messages.is_empty(),
        "宝箱脚本需要尚未支持的后续交互或世界操作"
    );
    crate::task_objectives::reconcile_item_progress(&mut next)?;
    // Elemental boxes grant XP/numen/gold, not equipment. Apply resulting
    // effective maxima before the session commits/publishes the new player.
    crate::equipment::recalculate_player(&mut next, catalogues.items, today);
    crate::effects::clamp_player_resources(&mut next, catalogues.skills);
    if advance.effects.leveled_up {
        crate::effects::refill_player_resources_to_effective_max(&mut next, catalogues.skills);
    }
    // The transient opening bit dies with this VM. It is never saved on player.
    Ok(StagedOpening {
        player: next,
        drops,
        floor_items,
        advance,
    })
}
