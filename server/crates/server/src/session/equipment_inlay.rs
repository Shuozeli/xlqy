//! Uncapped single-attribute gem inlay session handler.
use super::projection::inventory_update;
use crate::equipment_progression::inlay::{self, InlayContext};
use crate::world::SharedWorld;
use xlqy3_shared::equipment_inlay::{EquipmentInlayAction, EquipmentInlayReject};
use xlqy3_shared::equipment_progression::InlayStat;
use xlqy3_shared::models::{PlayerState, S2cMsg};

fn context(world: &crate::world::World) -> InlayContext<'_> {
    InlayContext {
        rules: &world.data.equipment_inlay,
        today: crate::inventory::source_local_day(),
    }
}

pub(super) async fn handle(
    player: &mut PlayerState,
    world: &SharedWorld,
    action: EquipmentInlayAction,
    stat: Option<InlayStat>,
) -> Vec<S2cMsg> {
    let world = world.lock().await;
    let ctx = context(&world);
    match action {
        EquipmentInlayAction::Close => Vec::new(),
        EquipmentInlayAction::Preview => {
            vec![S2cMsg::EquipmentInlayState(inlay::state(ctx, player, None))]
        }
        EquipmentInlayAction::Inlay => {
            let Some(stat) = stat else {
                let outcome = Some((
                    EquipmentInlayReject::InvalidStat,
                    inlay::INVALID_STAT.to_string(),
                ));
                return vec![S2cMsg::EquipmentInlayState(inlay::state(
                    ctx, player, outcome,
                ))];
            };
            match inlay::apply(ctx, player, stat) {
                Ok(applied) => {
                    tracing::info!(
                        category = "inlay",
                        actor = %player.name,
                        item = %applied.item_name,
                        stat = applied.stat.key(),
                        gem = %applied.gem,
                        cost = applied.cost,
                        stacks = applied.new_stacks,
                        total_bonus = applied.total_bonus,
                        "equipment gem inlay applied"
                    );
                    vec![
                        S2cMsg::EquipmentInlayState(inlay::state(
                            ctx,
                            player,
                            Some((EquipmentInlayReject::None, applied.message)),
                        )),
                        inventory_update(player),
                    ]
                }
                Err(rejection) => vec![S2cMsg::EquipmentInlayState(inlay::state(
                    ctx,
                    player,
                    Some(rejection),
                ))],
            }
        }
    }
}
