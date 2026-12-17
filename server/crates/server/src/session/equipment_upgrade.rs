//! 欧冶子 one-step upgrade window over the authenticated session.
//!
//! The dialogue host `OpenEquipmentUpgrade` registers the window for this
//! player on the current map and sends the preview. `C2sEquipmentUpgrade`
//! only works while that window is open on the same map; Confirm recomputes
//! the plan, rejects a plan whose target differs from the preview (Stale),
//! applies it and answers result + inventory + the next preview.
//!
//! The same window has a second mode, 锻造神器 (仙器 → 神器, equipment
//! progression v2): the client sends `mode = ForgeArtifact` and the server
//! answers with `crate::equipment_progression::forge` previews and results.
use super::projection::inventory_update;
use crate::equipment_lines::{self, UpgradeContext};
use crate::equipment_progression::forge;
use xlqy3_shared::equipment_upgrade::{
    EquipmentUpgradeAction, EquipmentUpgradeMode, EquipmentUpgradePreview, EquipmentUpgradeReject,
    EquipmentUpgradeResult,
};
use xlqy3_shared::models::{PlayerState, S2cMsg};

const NOT_OPEN: &str = "请先与欧冶子对话";
const STALE: &str = "装备已经变化，请重新确认";

fn context(world: &crate::world::World) -> UpgradeContext<'_> {
    UpgradeContext {
        items: &world.data.items,
        crafting: &world.data.crafting,
        lines: &world.data.equipment_lines,
        today: crate::inventory::source_local_day(),
    }
}

fn rejected_result(
    kind: EquipmentUpgradeReject,
    message: &str,
    mode: EquipmentUpgradeMode,
) -> S2cMsg {
    S2cMsg::EquipmentUpgradeResult(EquipmentUpgradeResult {
        reject: kind,
        message: message.into(),
        mode,
        ..EquipmentUpgradeResult::default()
    })
}

fn preview_for(
    context: UpgradeContext<'_>,
    player: &PlayerState,
    mode: EquipmentUpgradeMode,
) -> EquipmentUpgradePreview {
    let preview = match mode {
        EquipmentUpgradeMode::Upgrade => equipment_lines::preview(context, player),
        EquipmentUpgradeMode::ForgeArtifact => forge::preview(context, player),
    };
    // 神兵工坊 shows 强化 beside 升级 and 锻造: every preview carries the
    // table its 强化 page computes from, and today's 每日必成.
    EquipmentUpgradePreview {
        enhance: Some(context.crafting.enhancement_table(player, context.today)),
        ..preview
    }
}

/// The system line that tells every client, also one that does not know the
/// table, that today's 每日必成 is still there.
pub(super) fn sure_success_line(
    player: &PlayerState,
    world: &crate::world::World,
) -> Option<S2cMsg> {
    let text = world
        .data
        .crafting
        .enhancement_changes()
        .sure_available_line(
            player.enhance_sure_day,
            crate::inventory::source_local_day(),
        )?;
    Some(S2cMsg::Chat {
        channel: xlqy3_shared::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text,
    })
}

/// The dialogue opened the window: remember it and send the first preview.
pub(super) fn opened_in(player: &PlayerState, world: &mut crate::world::World) -> S2cMsg {
    world
        .equipment_upgrade_windows
        .insert(player.name.clone(), player.map.clone());
    world.equipment_refine_pending.remove(&player.name);
    S2cMsg::EquipmentUpgradePreview(preview_for(
        context(&world),
        player,
        EquipmentUpgradeMode::Upgrade,
    ))
}

pub(super) fn window_open(world: &crate::world::World, player: &PlayerState) -> bool {
    world
        .equipment_upgrade_windows
        .get(&player.name)
        .is_some_and(|map| *map == player.map)
}

/// Handle one `C2sEquipmentUpgrade`; returns the messages to send in order.
pub(super) fn handle_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    action: EquipmentUpgradeAction,
    target_template_id: &str,
    mode: EquipmentUpgradeMode,
) -> Vec<S2cMsg> {
    if action == EquipmentUpgradeAction::Close {
        world.equipment_upgrade_windows.remove(&player.name);
        world.equipment_refine_pending.remove(&player.name);
        return Vec::new();
    }
    if !window_open(&world, player) {
        world.equipment_upgrade_windows.remove(&player.name);
        world.equipment_refine_pending.remove(&player.name);
        return vec![match action {
            EquipmentUpgradeAction::Confirm => {
                rejected_result(EquipmentUpgradeReject::NotOpen, NOT_OPEN, mode)
            }
            _ => S2cMsg::EquipmentUpgradePreview(EquipmentUpgradePreview {
                reject: EquipmentUpgradeReject::NotOpen,
                message: NOT_OPEN.into(),
                mode,
                ..EquipmentUpgradePreview::default()
            }),
        }];
    }
    let context = context(&world);
    if action == EquipmentUpgradeAction::Preview {
        return vec![S2cMsg::EquipmentUpgradePreview(preview_for(
            context, player, mode,
        ))];
    }
    match mode {
        EquipmentUpgradeMode::Upgrade => confirm_upgrade(context, player, target_template_id),
        EquipmentUpgradeMode::ForgeArtifact => confirm_forge(context, player, target_template_id),
    }
}

fn confirm_upgrade(
    context: UpgradeContext<'_>,
    player: &mut PlayerState,
    target_template_id: &str,
) -> Vec<S2cMsg> {
    let mode = EquipmentUpgradeMode::Upgrade;
    let plan = match equipment_lines::upgrade_plan(context, player) {
        Ok(plan) if plan.target.template_id == target_template_id => plan,
        Ok(_) => {
            return vec![
                rejected_result(EquipmentUpgradeReject::Stale, STALE, mode),
                S2cMsg::EquipmentUpgradePreview(preview_for(context, player, mode)),
            ];
        }
        Err(reject) => {
            return vec![
                rejected_result(reject.kind, &reject.message, mode),
                S2cMsg::EquipmentUpgradePreview(preview_for(context, player, mode)),
            ];
        }
    };
    match equipment_lines::apply_upgrade(context, player, &plan) {
        Ok(_) => {
            // 日志: the craft-slot item became the next tier of its line.
            let names = (&*plan.current.name, &*plan.target.name, &*plan.target.template_id);
            crate::player_log::tier_up(player, names, (plan.current.tier, plan.target.tier), plan.gold);
            vec![
                S2cMsg::EquipmentUpgradeResult(EquipmentUpgradeResult {
                    ok: true,
                    reject: EquipmentUpgradeReject::None,
                    message: String::new(),
                    item: equipment_lines::preview(context, player).current,
                    gem: plan.gem.clone(),
                    gem_count: plan.gem_count,
                    gold_spent: plan.gold,
                    numen_spent: plan.numen,
                    mode,
                }),
                inventory_update(player),
                S2cMsg::GoldUpdate {
                    gold: player.gold,
                    store_gold: player.store_gold,
                },
                S2cMsg::EquipmentUpgradePreview(preview_for(context, player, mode)),
            ]
        }
        Err(error) => {
            tracing::error!(%error, player = %player.name, "equipment upgrade apply failed");
            vec![rejected_result(
                EquipmentUpgradeReject::NotUpgradable,
                equipment_lines::NOT_UPGRADABLE_MESSAGE,
                mode,
            )]
        }
    }
}

fn confirm_forge(
    context: UpgradeContext<'_>,
    player: &mut PlayerState,
    target_template_id: &str,
) -> Vec<S2cMsg> {
    let mode = EquipmentUpgradeMode::ForgeArtifact;
    let plan = match forge::forge_plan(context, player) {
        Ok(plan) if plan.template_id == target_template_id => plan,
        Ok(_) => {
            return vec![
                rejected_result(EquipmentUpgradeReject::Stale, STALE, mode),
                S2cMsg::EquipmentUpgradePreview(preview_for(context, player, mode)),
            ];
        }
        Err(reject) => {
            return vec![
                rejected_result(reject.kind, &reject.message, mode),
                S2cMsg::EquipmentUpgradePreview(preview_for(context, player, mode)),
            ];
        }
    };
    let current = forge::preview(context, player).current;
    match forge::apply_forge(context, player, &plan, &mut rand::thread_rng()) {
        Ok(_) => {
            crate::player_log::record(
                player,
                xlqy3_shared::player_log::PlayerLogEntry::equipment_forged(
                    &plan.name,
                    &plan.template_id,
                    plan.gold,
                ),
            );
            let item = current.map(|mut item| {
                item.item_class = 4;
                item
            });
            vec![
                S2cMsg::EquipmentUpgradeResult(EquipmentUpgradeResult {
                    ok: true,
                    reject: EquipmentUpgradeReject::None,
                    message: xlqy3_shared::tr!("{}已锻造成神器", plan.name),
                    item,
                    gem: plan.fragment.to_string(),
                    gem_count: plan.fragment_count,
                    gold_spent: plan.gold,
                    numen_spent: plan.numen,
                    mode,
                }),
                inventory_update(player),
                S2cMsg::GoldUpdate {
                    gold: player.gold,
                    store_gold: player.store_gold,
                },
                S2cMsg::EquipmentUpgradePreview(preview_for(context, player, mode)),
            ]
        }
        Err(error) => {
            tracing::error!(%error, player = %player.name, "equipment forge apply failed");
            vec![rejected_result(
                EquipmentUpgradeReject::NotForgeable,
                forge::NOT_FORGEABLE,
                mode,
            )]
        }
    }
}
