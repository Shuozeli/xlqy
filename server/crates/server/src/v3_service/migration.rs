//! Zero-loss login migration from retired dual-bag (`rec.bag` · 百宝囊) into
//! the single 1,000-slot `world.bag` (overflowing into 2,000-slot `world.store`,
//! never `MailboxState`; if all 3,000/3,000 slots are full, residual items stay
//! untouched in drain-only `rec.bag` until next login).

use xlqy3_shared::models::PlayerState;
use xlqy3_shared::v3::bag::V3StackItem;
use xlqy3_shared::v3::equipment::V3EquipmentItem;

use crate::inventory::add_to_bag;
use crate::items::ItemCatalogue;
use crate::v3_store::V3PlayerRecord;

use super::gear::ordinary_equipment;
use super::world_bag::{add_to_store, ordinary_slot, MAX_CHUNK_UNITS};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LoginMigrationReport {
    pub(crate) changed: bool,
    pub(crate) reconciled_stalled: usize,
    pub(crate) cleared_stale_uids: usize,
    pub(crate) moved_to_bag: usize,
    pub(crate) moved_to_store: usize,
    pub(crate) residual_count: usize,
    pub(crate) notice: Option<String>,
}

/// Migrate any legacy `rec.bag` (`stalled_equips`, `equip_bag`, `item_bag`)
/// into `player.inventory` (`sale` / `bag` / overflow `store`) with zero data
/// loss. Runs in `admit_character_session` after `v3::load_record` +
/// `offline_edits::catch_up` and before `player.end_step`.
pub(crate) fn migrate_legacy_bag_on_login(
    player: &mut PlayerState,
    rec: &mut V3PlayerRecord,
    catalogue: &ItemCatalogue,
    now_ms: u64,
) -> LoginMigrationReport {
    let mut report = LoginMigrationReport::default();

    // Fast path: check if legacy bag is already empty and no stale `item_uid != 0` exists.
    let has_stale_uid = [&player.inventory.sale, &player.inventory.bag, &player.inventory.store, &player.inventory.equip]
        .into_iter()
        .any(|slots| slots.iter().flatten().any(|it| it.item_uid != 0));
    if rec.bag.is_empty() && !has_stale_uid {
        if rec.bag.next_uid != 0 {
            rec.bag.next_uid = 0;
            report.changed = true;
        }
        return report;
    }

    // Step 1: Reconcile `rec.bag.stalled_equips` with `player.inventory.sale`
    // (rebuild via `ordinary_equipment`, preserve `sale_price`, clear `item_uid = 0`;
    // orphan stalled equips join equip migration list); also clear any stale
    // `item_uid != 0` in `bag` / `store` / `equip`.
    let mut stalled = std::mem::take(&mut rec.bag.stalled_equips);
    player.inventory.sale.edit_where(
        |it| it.item_uid != 0,
        |cell| {
            let slot = cell.as_mut().expect("matched sale slot");
            let uid = slot.item_uid;
            if let Some(piece) = stalled.remove(&uid) {
                if let Some(mut rebuilt) = ordinary_equipment(catalogue, &piece, now_ms) {
                    rebuilt.sale_price = slot.sale_price;
                    rebuilt.item_uid = 0;
                    *slot = rebuilt;
                    report.reconciled_stalled += 1;
                    report.changed = true;
                } else {
                    slot.item_uid = 0;
                    report.cleared_stale_uids += 1;
                    report.changed = true;
                }
            } else {
                slot.item_uid = 0;
                report.cleared_stale_uids += 1;
                report.changed = true;
            }
        },
    );
    for slots in [
        &mut player.inventory.bag,
        &mut player.inventory.store,
        &mut player.inventory.equip,
    ] {
        slots.edit_where(
            |it| it.item_uid != 0,
            |cell| {
                cell.as_mut().expect("matched slot").item_uid = 0;
                report.cleared_stale_uids += 1;
                report.changed = true;
            },
        );
    }

    // Step 2: Sort `equip_bag` + orphan stalled equips highest rarity/gold-affix
    // count first -> `ordinary_equipment` (`item_uid = 0`) -> `add_to_bag` ->
    // overflow `player.inventory.store` -> residual stays in `rec.bag.equip_bag`.
    let mut equips: Vec<V3EquipmentItem> = std::mem::take(&mut rec.bag.equip_bag);
    equips.extend(stalled.into_values());
    equips.sort_by(|a, b| {
        let key = |p: &V3EquipmentItem| {
            (
                p.tier as u8,
                p.gold_affix_count(),
                p.has_active_enchant(now_ms),
                p.enhance_stars,
                p.affixes.len(),
                p.level,
            )
        };
        key(b).cmp(&key(a))
    });
    let mut residual_equips = Vec::new();
    for piece in equips {
        let Some(mut slot) = ordinary_equipment(catalogue, &piece, now_ms) else {
            residual_equips.push(piece);
            continue;
        };
        slot.item_uid = 0;
        if add_to_bag(&mut player.inventory, catalogue, slot.clone()).is_ok() {
            report.moved_to_bag += 1;
            report.changed = true;
        } else if add_to_store(&mut player.inventory, catalogue, slot).is_ok() {
            report.moved_to_store += 1;
            report.changed = true;
        } else {
            residual_equips.push(piece);
        }
    }
    rec.bag.equip_bag = residual_equips;

    // Step 3: Split `item_bag` `u64` quantities into `min(stack_limit, 10_000)`
    // chunks -> `ordinary_slot` -> `add_to_bag` -> overflow `store` ->
    // residual stays in `rec.bag.item_bag`.
    let stacks: Vec<V3StackItem> = std::mem::take(&mut rec.bag.item_bag);
    let mut residual_stacks = Vec::new();
    for mut stack in stacks {
        if stack.quantity == 0 {
            report.changed = true;
            continue;
        }
        let Some(definition) = catalogue.definition(&stack.name) else {
            residual_stacks.push(stack);
            continue;
        };
        let chunk_limit = u64::from(definition.behavior.stack.limit.max(1)).min(MAX_CHUNK_UNITS);
        while stack.quantity > 0 {
            let units = stack.quantity.min(chunk_limit) as u16;
            let Some(slot) = ordinary_slot(catalogue, &stack, units) else {
                break;
            };
            if add_to_bag(&mut player.inventory, catalogue, slot.clone()).is_ok() {
                stack.quantity -= u64::from(units);
                report.moved_to_bag += 1;
                report.changed = true;
            } else if add_to_store(&mut player.inventory, catalogue, slot).is_ok() {
                stack.quantity -= u64::from(units);
                report.moved_to_store += 1;
                report.changed = true;
            } else {
                break;
            }
        }
        if stack.quantity > 0 {
            residual_stacks.push(stack);
        }
    }
    rec.bag.item_bag = residual_stacks;

    // Step 4: Advance legacy `auto_recycle.seen_instance_id` so auto-decompose
    // never touches migrated items.
    if report.moved_to_bag > 0 || report.moved_to_store > 0 || report.reconciled_stalled > 0 {
        player.equipment_progress.auto_recycle.seen_instance_id =
            player.inventory.next_source_instance_id;
    }
    if rec.bag.is_empty() && rec.bag.next_uid != 0 {
        rec.bag.next_uid = 0;
        report.changed = true;
    }

    report.residual_count = rec.bag.equip_bag.len() + rec.bag.item_bag.len();

    // Step 5: Queue clear login system notice.
    let moved_total = report.moved_to_bag + report.moved_to_store;
    if report.residual_count > 0 {
        report.notice = Some(if moved_total > 0 {
            xlqy3_shared::tr!(
                "【背包合并】已迁入 {} 组物品（背包 {} · 仓库 {}），背包与仓库均已满，尚有 {} 组原百宝囊物品暂存待迁，请清理空位后重新登录自动迁入。",
                moved_total,
                report.moved_to_bag,
                report.moved_to_store,
                report.residual_count
            )
        } else {
            xlqy3_shared::tr!(
                "【背包合并】背包与仓库均已满，尚有 {} 组原百宝囊物品暂存待迁，请清理空位后重新登录自动迁入。",
                report.residual_count
            )
        });
    } else if report.moved_to_store > 0 {
        report.notice = Some(xlqy3_shared::tr!(
            "【背包合并】原百宝囊物品已全部无损合并：{} 组进入背包，{} 组自动存入仓库。",
            report.moved_to_bag,
            report.moved_to_store
        ));
    } else if report.moved_to_bag > 0 {
        report.notice = Some(xlqy3_shared::tr!(
            "【背包合并】原百宝囊中的 {} 组物品已全部无损合并至背包。",
            report.moved_to_bag
        ));
    }

    report
}
