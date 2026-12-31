//! Batch equipment recycle session handler.
use super::projection::{attr_update_with, inventory_update};
use crate::equipment_progression::recycle::{self, RecycleContext};
use crate::equipment_progression::recycle_decompose::{self, DecomposeContext, DecomposeFilter};
use xlqy3_shared::equipment_recycle::{AutoRecycleRequest, EquipmentRecycleAction};
use xlqy3_shared::models::{PlayerState, S2cMsg};

fn context(world: &crate::world::World) -> RecycleContext<'_> {
    RecycleContext {
        rules: &world.data.equipment_recycle,
        items: &world.data.items,
        today: crate::inventory::source_local_day(),
    }
}

fn decompose_context(world: &crate::world::World) -> DecomposeContext<'_> {
    DecomposeContext {
        crafting: &world.data.crafting,
        items: &world.data.items,
        today: crate::inventory::source_local_day(),
    }
}

/// The panel state with the 一键分解 preview and the stored 自动回收.
fn panel(
    world: &crate::world::World,
    player: &PlayerState,
    class_mask: u8,
    message: String,
) -> S2cMsg {
    let mut state = recycle::state(context(world), player, class_mask, message);
    state.decompose_items = recycle_decompose::preview(
        decompose_context(world),
        player,
        DecomposeFilter::ALL,
    );
    state.auto = recycle_decompose::auto_request(player);
    S2cMsg::EquipmentRecycleState(state)
}

fn system_line(text: String) -> S2cMsg {
    xlqy3_shared::chat_channel::gain(text)
}

/// 自动回收 on the player's next action (`handle_msg_inner`): the bag update,
/// the materials line and, when the panel is open, nothing else is needed.
pub(super) fn auto_recycle_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
) -> Vec<S2cMsg> {
    if crate::social::is_red_v2(player) || !player.equipment_progress.auto_recycle.active() {
        return Vec::new();
    }
    let outcome = crate::session::world_job::run_in(world, player, |world, job_player| {
        crate::session::world_job::with_player(world, job_player, |world, player| {
            recycle_decompose::auto_recycle_new_items(
                decompose_context(&world),
                player,
                &mut rand::thread_rng(),
            )
        })
    });
    let Some(outcome) = outcome else {
        return Vec::new();
    };
    tracing::info!(
        category = "recycle",
        actor = %player.name,
        count = outcome.decomposed,
        items = ?outcome.materials,
        "equipment auto-decomposed"
    );
    vec![inventory_update(player), system_line(outcome.message)]
}

pub(super) fn handle_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    action: EquipmentRecycleAction,
    class_mask: u8,
    auto: AutoRecycleRequest,
) -> Vec<S2cMsg> {
    let (mut out, recycled) = {
        let world_guard = &mut *world;
        let ctx = context(&world_guard);
        match action {
            EquipmentRecycleAction::Close => return Vec::new(),
            EquipmentRecycleAction::Preview => {
                return vec![panel(&world_guard, player, class_mask, String::new())];
            }
            EquipmentRecycleAction::SetAutoRecycle => {
                recycle_decompose::set_auto(player, auto);
                let line = if auto.enabled {
                    xlqy3_shared::tr!("已开启自动回收：新获得的符合条件的装备将自动分解为材料")
                } else {
                    xlqy3_shared::tr!("已关闭自动回收")
                };
                return vec![panel(&world_guard, player, class_mask, line.to_string())];
            }
            EquipmentRecycleAction::Decompose => {
                if crate::social::is_red_v2(player) {
                    return vec![panel(
                        &world_guard,
                        player,
                        class_mask,
                        xlqy3_shared::tr!("红名期间禁止分解装备").to_string(),
                    )];
                }
                let outcome = recycle_decompose::decompose_all(
                    decompose_context(&world_guard),
                    player,
                    &mut rand::thread_rng(),
                );
                let mut out = vec![panel(&world_guard, player, class_mask, outcome.message.clone())];
                if outcome.decomposed > 0 {
                    tracing::info!(
                        category = "recycle",
                        actor = %player.name,
                        count = outcome.decomposed,
                        items = ?outcome.materials,
                        "equipment batch decomposed"
                    );
                    out.push(inventory_update(player));
                    out.push(system_line(outcome.message));
                }
                return out;
            }
            EquipmentRecycleAction::Recycle => {
                if crate::social::is_red_v2(player) {
                    return vec![panel(
                        &world_guard,
                        player,
                        class_mask,
                        xlqy3_shared::tr!("红名期间禁止回收装备").to_string(),
                    )];
                }
                let outcome = recycle::execute(ctx, player, class_mask, &mut rand::thread_rng());
                let mut out = vec![panel(&world_guard, player, class_mask, outcome.message.clone())];
                if outcome.recycled_count > 0 {
                    tracing::info!(
                        category = "recycle",
                        actor = %player.name,
                        count = outcome.recycled_count,
                        gold = outcome.gold,
                        numen = outcome.numen,
                        items = ?outcome.items,
                        "equipment batch recycled"
                    );
                    out.push(inventory_update(player));
                    out.push(S2cMsg::GoldUpdate {
                        gold: player.gold,
                        store_gold: player.store_gold,
                    });
                    out.push(system_line(outcome.message));
                }
                (out, outcome.recycled_count > 0)
            }
        }
    };
    if recycled {
        out.push(attr_update_with(player, &world.data));
    }
    out
}
