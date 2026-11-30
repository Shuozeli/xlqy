use xlqy_core::EquipSlot;

pub const WINDOW: (f32, f32, f32, f32) = (490.0, 18.0, 309.0, 408.0);
pub const PANEL: (f32, f32, f32, f32) = (490.0, 18.0, 309.0, 376.0);
pub const CLOSE: (f32, f32, f32, f32) = (779.0, 28.0, 15.0, 15.0);
pub const TOOLBAR: (f32, f32, f32, f32) = (490.0, 394.0, 309.0, 32.0);
pub const PREVIOUS: (f32, f32, f32, f32) = (497.0, 400.0, 65.0, 20.0);
pub const PAGE: (f32, f32, f32, f32) = (568.0, 400.0, 65.0, 20.0);
pub const NEXT: (f32, f32, f32, f32) = (639.0, 400.0, 65.0, 20.0);
pub const SORT: (f32, f32, f32, f32) = (710.0, 400.0, 40.0, 20.0);
pub const RECYCLE: (f32, f32, f32, f32) = (752.0, 400.0, 40.0, 20.0);
pub const GOLD_ICON: (f32, f32, f32, f32) = (598.0, 368.0, 16.0, 15.0);
pub const GOLD_TEXT: (f32, f32, f32, f32) = (621.0, 370.0, 120.0, 12.0);
pub const VENDING: (f32, f32, f32, f32) = (515.0, 367.0, 74.0, 20.0);
pub const LOCK: (f32, f32, f32, f32) = (701.0, 367.0, 74.0, 20.0);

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

pub const ATTRIBUTES: [(f32, f32, f32, f32); 6] = [
    (735.0, 63.0, 55.0, 12.0),
    (735.0, 81.0, 55.0, 12.0),
    (735.0, 99.0, 55.0, 12.0),
    (735.0, 117.0, 55.0, 12.0),
    (735.0, 135.0, 55.0, 12.0),
    (735.0, 153.0, 55.0, 12.0),
];

pub fn bag(index: usize) -> (f32, f32, f32, f32) {
    (
        497.0 + (index % 8) as f32 * 37.0,
        179.0 + (index / 8) as f32 * 37.0,
        36.0,
        36.0,
    )
}
