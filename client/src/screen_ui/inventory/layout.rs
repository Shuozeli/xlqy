use xlqy_core::EquipSlot;

/// Classic `panel-inventory_f000.png` (`309×376`) docked flush right at
/// `(490, 18)` — zero overlap with left-side panels (`0..318`) or the center
/// hero viewport (`320..480`) — plus a compact `50px` bottom extension bar
/// (`309×426` total, `y=18..444`, clear of the `y=535` bottom HUD).
pub const WINDOW: (f32, f32, f32, f32) = (490.0, 18.0, 309.0, 426.0);
pub const PANEL: (f32, f32, f32, f32) = (490.0, 18.0, 309.0, 376.0);
pub const EXTENSION: (f32, f32, f32, f32) = (490.0, 394.0, 309.0, 50.0);

pub const CLOSE: (f32, f32, f32, f32) = (779.0, 28.0, 15.0, 15.0);
/// Seamless dark-jade footer strip strictly inside the panel's gold borders
/// and clear of both bottom pink corner gems (`x=504..785, y=365..387`).
pub const FOOTER_BACKING: (f32, f32, f32, f32) = (504.0, 365.0, 281.0, 22.0);
/// Wide sculpted money capsule (`157px` wide) holding the coin icon + `130px` text readout.
pub const GOLD_BOX: (f32, f32, f32, f32) = (505.0, 366.0, 157.0, 21.0);
pub const GOLD_ICON: (f32, f32, f32, f32) = (509.0, 369.0, 15.0, 15.0);
pub const GOLD_TEXT: (f32, f32, f32, f32) = (527.0, 367.0, 130.0, 19.0);
pub const VENDING: (f32, f32, f32, f32) = (668.0, 366.0, 56.0, 21.0);
pub const LOCK: (f32, f32, f32, f32) = (728.0, 366.0, 56.0, 21.0);

/// Uniform `36×36` slot size shared 1:1 between paper-doll equipment slots and
/// the `8×5` unified single bag grid below.
pub const EQUIP_SLOT_SIZE: f32 = 36.0;

/// Exact original 10 equipment slot coordinates from `panel-inventory_f000.png`.
pub const EQUIPMENT: [(f32, f32, EquipSlot); 10] = [
    (597.0, 52.0, EquipSlot::Head),
    (597.0, 94.0, EquipSlot::Body),
    (638.0, 75.0, EquipSlot::Ring1),
    (638.0, 119.0, EquipSlot::Ring2),
    (597.0, 136.0, EquipSlot::Wrist),
    (557.0, 94.0, EquipSlot::Robe),
    (557.0, 136.0, EquipSlot::Foot),
    (557.0, 52.0, EquipSlot::Weapon),
    (516.0, 119.0, EquipSlot::Mount),
    (516.0, 75.0, EquipSlot::Pet),
];

pub fn equip_slot_label(slot: EquipSlot) -> &'static str {
    match slot {
        EquipSlot::Head => xlqy_core::tr!("头盔"),
        EquipSlot::Body => xlqy_core::tr!("项链"),
        EquipSlot::Ring1 | EquipSlot::Ring2 => xlqy_core::tr!("戒指"),
        EquipSlot::Wrist => xlqy_core::tr!("护腕"),
        EquipSlot::Robe => xlqy_core::tr!("衣服"),
        EquipSlot::Foot => xlqy_core::tr!("靴子"),
        EquipSlot::Weapon => xlqy_core::tr!("武器"),
        EquipSlot::Mount => xlqy_core::tr!("坐骑"),
        EquipSlot::Pet => xlqy_core::tr!("宠物"),
    }
}

/// Exact original 6 attribute value coordinates beside the artwork's labels.
pub const ATTRIBUTES: [(f32, f32, f32, f32); 6] = [
    (735.0, 63.0, 55.0, 12.0),
    (735.0, 81.0, 55.0, 12.0),
    (735.0, 99.0, 55.0, 12.0),
    (735.0, 117.0, 55.0, 12.0),
    (735.0, 135.0, 55.0, 12.0),
    (735.0, 153.0, 55.0, 12.0),
];

/// Exact original `8×5` (40 slots/page) `36×36` grid from `panel-inventory_f000.png`.
pub fn bag(index: usize) -> (f32, f32, f32, f32) {
    (
        497.0 + (index % 8) as f32 * 37.0,
        179.0 + (index / 8) as f32 * 37.0,
        36.0,
        36.0,
    )
}

/// Bottom extension Row 1: 8 single-row category filter pills (`全部`..`任务`).
pub fn filter_pill(index: usize) -> (f32, f32, f32, f32) {
    (494.0 + index as f32 * 37.8, 397.0, 36.0, 18.0)
}

/// Bottom extension Row 2: pager, search box, RPG sort, repair, filter modal, recycle.
pub const PREV: (f32, f32, f32, f32) = (494.0, 419.0, 20.0, 20.0);
pub const PAGE: (f32, f32, f32, f32) = (515.0, 419.0, 30.0, 20.0);
pub const NEXT: (f32, f32, f32, f32) = (546.0, 419.0, 20.0, 20.0);
pub const SEARCH: (f32, f32, f32, f32) = (568.0, 419.0, 54.0, 20.0);
pub const SORT: (f32, f32, f32, f32) = (625.0, 419.0, 38.0, 20.0);
pub const REPAIR: (f32, f32, f32, f32) = (666.0, 419.0, 40.0, 20.0);
pub const FILTER: (f32, f32, f32, f32) = (709.0, 419.0, 41.0, 20.0);
pub const RECYCLE: (f32, f32, f32, f32) = (753.0, 419.0, 42.0, 20.0);
