//! The menu of an item.

use super::*;

pub(super) fn build_item_menu(model: &UiModel, world: &WorldSnapshot) -> Option<ItemMenuView> {
    let menu = model.item_menu.as_ref()?;
    let occupant = crate::slot_occupant(world, menu.slot)?;
    if occupant.id != menu.item.id || occupant.qty != menu.item.qty {
        return None;
    }
    let mut rows: Vec<ItemMenuRowView> = if matches!(menu.slot, SlotRef::Equip(_)) {
        [crate::tr!("卸下"), crate::tr!("修理")]
            .into_iter()
            .enumerate()
            .map(|(index, label)| ItemMenuRowView {
                index: index as u8,
                label,
            })
            .collect()
    } else {
        [
            crate::tr!("使用"),
            crate::tr!("装备"),
            crate::tr!("命名"),
            crate::tr!("认主"),
            crate::tr!("拆分"),
            crate::tr!("出售"),
            crate::tr!("销毁"),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, label)| ItemMenuRowView {
            index: index as u8,
            label,
        })
        .collect()
    };
    // 批量使用 sits right under 使用, for stacks only. The seven source rows
    // keep their action numbers.
    if menu.offers_batch_use() {
        rows.insert(
            1,
            ItemMenuRowView {
                index: ITEM_MENU_BATCH_USE,
                label: crate::tr!("批量使用"),
            },
        );
    }
    if menu.shown_place().is_some() {
        rows.push(ItemMenuRowView {
            index: ITEM_MENU_SHOW,
            label: crate::tr!("展示"),
        });
    }
    let extra_height = 20 * (rows.len() as i32 - 7).max(0);
    Some(ItemMenuView {
        slot: menu.slot,
        item_name: occupant.name,
        x: menu.anchor_x.clamp(0, 742) as f32,
        y: menu.anchor_y.clamp(0, 430 - extra_height) as f32,
        rows,
    })
}
