//! Source item classes and the `SetItemAppe` random-attribute roll table.
//!
//! Source `SetItemAppe` (archive/xlqy2/GameServer/Src/GameMain.cpp) rolls
//! exactly one bit from each inclusive `GmRandom(min, max)` range, in this
//! order, for an item of the given class:
//!
//! | class | ranges |
//! |---|---|
//! | 0 凡器 | 增加类 20–22 |
//! | 1 法器 | 提高类 0–3, 增加类 20–22 |
//! | 2 宝器 | + 附加攻 12–14, 防加防 16–18 |
//! | 3 仙器 | + 摄取类 8–10 |
//! | 4 神器 | + 回复类 4–6 |
//!
//! The 18 attribute scrolls (`Task/物品/*卷轴.txt`, `AddItemAppe`) add bits
//! from exactly these ranges, so a roll bit and a scroll bit are the same
//! bit; [`super::timed_effects`] tells them apart.

use rand::Rng;

/// Source `m_Class` of a 仙器 (凡器, 法器, 宝器, 仙器, 神器).
pub(crate) const IMMORTAL_CLASS: i32 = 3;
/// Source `m_Class` of a 神器.
pub(crate) const ARTIFACT_CLASS: i32 = 4;
/// Source `m_Quality` maximum (`KsItem::LoadFromIni` clamps to 4): 极品.
pub(crate) const TOP_QUALITY: i32 = 4;
/// Source pet kind (`ITEM_PET`); kinds below it are equipment and mounts.
pub(crate) const SOURCE_PET_KIND: u8 = 8;

/// Every roll range in source order: 提高类, 增加类, 附加攻, 防加防, 摄取类, 回复类.
pub(crate) const ROLL_RANGES: [(u32, u32); 6] =
    [(0, 3), (20, 22), (12, 14), (16, 18), (8, 10), (4, 6)];

/// The ranges `SetItemAppe` rolls for `item_class`, in call order.
pub(crate) fn roll_ranges(item_class: i32) -> &'static [(u32, u32)] {
    match item_class {
        0 => &ROLL_RANGES[1..2],
        1 => &ROLL_RANGES[..2],
        2 => &ROLL_RANGES[..4],
        3 => &ROLL_RANGES[..5],
        4 => &ROLL_RANGES[..6],
        _ => &[],
    }
}

/// Mask of every bit inside `range`.
pub(crate) const fn range_mask((low, high): (u32, u32)) -> u32 {
    let mut mask = 0_u32;
    let mut bit = low;
    while bit <= high {
        mask |= 1 << bit;
        bit += 1;
    }
    mask
}

/// Union of every bit any roll range can produce (`0x77777F`).
pub(crate) const ALL_ROLL_BITS: u32 = {
    let mut mask = 0_u32;
    let mut index = 0;
    while index < ROLL_RANGES.len() {
        mask |= range_mask(ROLL_RANGES[index]);
        index += 1;
    }
    mask
};

/// Source `SetItemAppe`: one bit per range of `item_class`, in source order.
pub(crate) fn roll_appearance<R: Rng + ?Sized>(item_class: i32, rng: &mut R) -> u32 {
    let mut flags = 0_u32;
    for &(low, high) in roll_ranges(item_class) {
        flags |= 1_u32 << rng.gen_range(low..=high);
    }
    flags
}

/// Whether `kind` is an equipment piece or a mount (not a pet or other item).
pub(crate) const fn is_equipment_or_mount(kind: u8) -> bool {
    kind < SOURCE_PET_KIND
}

/// Visit every owned item slot on `player` (`is_equipped = true` for `equip`).
pub(crate) fn for_each_item_mut(
    player: &mut xlqy3_shared::models::PlayerState,
    mut f: impl FnMut(&mut xlqy3_shared::models::ItemSlot, bool),
) {
    for item in player.inventory.equip.iter_mut().flatten() {
        f(item, true);
    }
    for container in [
        player.inventory.bag.as_mut_slice(),
        player.inventory.quick.as_mut_slice(),
        player.inventory.craft.as_mut_slice(),
        player.inventory.sale.as_mut_slice(),
        player.inventory.store.as_mut_slice(),
    ] {
        for item in container.iter_mut().flatten() {
            f(item, false);
        }
    }
    if let Some(item) = player.inventory.cursor.as_mut() {
        f(item, false);
    }
}
