use super::*;

pub(super) async fn handle_craft_prompt(
    action: u8,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<()> {
    // A world job (stage 3a, `session::world_job`).
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            let writer = &mut job_out;
            let (ok, sentence) = if player.item_lock {
                (
                    false,
                    xlqy3_shared::tr!("物品已经加锁，无法使用生活技能。").to_string(),
                )
            } else if action == 14 && !crate::v3_rules::is_permanent_refine_allowed() {
                (
                    false,
                    xlqy3_shared::tr!("装备品阶仅通过野外打怪与首领掉落获得，已关闭炼化")
                        .to_string(),
                )
            } else {
                let world = &mut *job_world;
                match world
                    .data
                    .crafting
                    .cost_prompt(action, player, &world.data.items)
                {
                    Some(crate::crafting::CostPrompt::Confirm(sentence)) => (true, sentence),
                    Some(crate::crafting::CostPrompt::Refuse(text)) => (false, text),
                    None => (false, String::new()),
                }
            };
            send!(
                writer,
                S2cMsg::CraftResult {
                    phase: CraftPhase::Confirm,
                    ok,
                    action,
                    operation: CraftOperation::from_u8(action)
                        .map(CraftOperation::source_name)
                        .unwrap_or_default()
                        .to_string(),
                    recipe: String::new(),
                    output: String::new(),
                    quantity: 0,
                    consumed: Vec::new(),
                    reason: sentence,
                    delay_seconds: 0,
                    gold: player.gold,
                    numen: player.numen,
                    skill_name: String::new(),
                    skill_level: 0,
                    skill_exp: 0,
                    remaining: 0,
                }
            );
            Ok(())
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn handle_craft(
    discard_guard: u64,
    action: u8,
    recipe: String,
    quantity: u8,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    visibility: &mut SessionVisibility,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
    player_state_publications: &mut Vec<PlayerStatePublication>,
    task_dialogue_publications: &mut Vec<TaskDialoguePublication>,
    task_world_publications: &mut Vec<TaskWorldPublication>,
    deleted_character_counts: &HashMap<String, u32>,
    active_character_names: &HashSet<String>,
    task_database_actions: &mut Vec<crate::task_ir::TaskDatabaseAction>,
) -> Result<()> {
    if action == crate::crafting::ENHANCE_ACTION && player.item_lock {
        // CombItem refuses every life skill on a locked inventory (ITEM-05).
        send!(
            writer,
            equipment_enhance::refused(player, "item-lock-life-skill")
        );
        return Ok(());
    }
    if action == crate::crafting::ENHANCE_ACTION {
        // A world job (stage 3a, `session::world_job`).
        let mut job_out = Out::new();
        let result = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                let writer = &mut job_out;
                let active_dialogue = job_world
                    .task_dialogues
                    .get(&player.name)
                    .map(|dialogue| dialogue.npc_id.clone());
                match equipment_enhance::decide(player, active_dialogue.as_deref()) {
                    equipment_enhance::Start::Busy => {
                        send!(writer, equipment_enhance::busy(player))
                    }
                    equipment_enhance::Start::StillPending => {
                        send!(writer, equipment_enhance::pending(player, "craft-busy"))
                    }
                    equipment_enhance::Start::Run => {
                        send!(writer, equipment_enhance::pending(player, "craft-pending"));
                        execute_source_detached_client_script_in(
                            crate::task_ir::ENHANCE_CONFIRM_SCRIPT,
                            crate::crafting::ENHANCE_INTERACTION,
                            player,
                            job_world,
                            visibility,
                            writer,
                            teleport_publications,
                            session_teleport_publications,
                            player_state_publications,
                            task_dialogue_publications,
                            task_world_publications,
                            deleted_character_counts,
                            active_character_names,
                            task_database_actions,
                        )?;
                    }
                }
                Ok(())
            })
        })
        .await;
        writer.append(&mut job_out);
        return result;
    }

    let operation = CraftOperation::from_u8(action);
    let blocked_refine = action == 14 && !crate::v3_rules::is_permanent_refine_allowed();
    let invalid_name = recipe.chars().count() > 18;
    let invalid_quantity =
        !(1..=99).contains(&quantity) || (quantity > 1 && !(5..=8).contains(&action));
    let destroy_error = if operation == Some(CraftOperation::Destroy) {
        crate::crafting::validate_destroy(player, discard_guard).err()
    } else {
        None
    };
    let result = if blocked_refine
        || operation.is_none()
        || invalid_name
        || invalid_quantity
        || destroy_error.is_some()
    {
        S2cMsg::CraftResult {
            phase: CraftPhase::Completed,
            ok: false,
            action,
            operation: operation
                .map(CraftOperation::source_name)
                .unwrap_or_default()
                .to_string(),
            recipe,
            output: String::new(),
            quantity: 0,
            consumed: Vec::new(),
            reason: if let Some(reason) = destroy_error {
                reason.into()
            } else if blocked_refine {
                xlqy3_shared::tr!("装备品阶仅通过野外打怪与首领掉落获得，已关闭炼化").into()
            } else if invalid_name {
                "craft-recipe-name-too-long".into()
            } else if invalid_quantity {
                "invalid-craft-quantity".into()
            } else {
                "invalid-craft-operation".into()
            },
            delay_seconds: 0,
            gold: player.gold,
            numen: player.numen,
            skill_name: String::new(),
            skill_level: 0,
            skill_exp: 0,
            remaining: 0,
        }
    } else if player.item_lock {
        // CombItem (Combined.cpp:309-314): 物品已经加锁，无法使用生活技能。
        S2cMsg::CraftResult {
            phase: CraftPhase::Completed,
            ok: false,
            action,
            operation: operation
                .map(CraftOperation::source_name)
                .unwrap_or_default()
                .to_string(),
            recipe,
            output: String::new(),
            quantity: 0,
            consumed: Vec::new(),
            reason: "item-lock-life-skill".into(),
            delay_seconds: 0,
            gold: player.gold,
            numen: player.numen,
            skill_name: String::new(),
            skill_level: 0,
            skill_exp: 0,
            remaining: 0,
        }
    } else if player.pending_craft.is_some() {
        let pending = player
            .pending_craft
            .as_ref()
            .expect("checked pending craft");
        S2cMsg::CraftResult {
            phase: CraftPhase::Pending,
            ok: false,
            action: pending.action,
            operation: CraftOperation::from_u8(pending.action)
                .expect("stored validated operation")
                .source_name()
                .to_string(),
            recipe: pending.recipe.clone(),
            output: String::new(),
            quantity: 0,
            consumed: Vec::new(),
            reason: "craft-busy".into(),
            delay_seconds: pending.ticks_remaining,
            gold: player.gold,
            numen: player.numen,
            skill_name: String::new(),
            skill_level: 0,
            skill_exp: 0,
            remaining: pending.quantity_remaining,
        }
    } else {
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                player.pending_craft = Some(PendingCraft {
                    discard_guard,
                    action,
                    recipe: recipe.clone(),
                    ticks_remaining: crate::crafting::SOURCE_CRAFT_DELAY_SECONDS,
                    quantity_remaining: quantity,
                });
            })
        })
        .await;
        S2cMsg::CraftResult {
            phase: CraftPhase::Pending,
            ok: true,
            action,
            operation: operation
                .expect("validated operation")
                .source_name()
                .to_string(),
            recipe,
            output: String::new(),
            quantity: 0,
            consumed: Vec::new(),
            reason: "craft-pending".into(),
            delay_seconds: crate::crafting::SOURCE_CRAFT_DELAY_SECONDS,
            gold: player.gold,
            numen: player.numen,
            skill_name: String::new(),
            skill_level: 0,
            skill_exp: 0,
            remaining: quantity,
        }
    };
    send!(writer, result);
    Ok(())
}
