use xlqy_core::EquipSlot;

/// XLQY 3.0 Adaptive Carved-Jade & Gilded-Bronze Infinite Bag (`476×496`),
/// cleanly docked right of all 320px left-side panels (`Shop`, `Storage`,
/// `Vending`, `Character`) and clear of the 18px top bar & 535px bottom HUD.
/// Reclaims the legacy 38px dead middle gap so Item & Equipment slots render
/// crisp `50×50` / `52×52` icons (`47×47` / `49×49` effective, >3× area!).
pub const WINDOW: (f32, f32, f32, f32) = (320.0, 22.0, 476.0, 496.0);

pub const LEFT_X: f32 = WINDOW.0 + 10.0;
pub const LEFT_W: f32 = 152.0;

pub const RIGHT_X: f32 = WINDOW.0 + 170.0;
pub const RIGHT_W: f32 = 296.0;

pub const CLOSE_BTN: (f32, f32, f32, f32) = (WINDOW.0 + 444.0, WINDOW.1 + 12.0, 22.0, 22.0);

pub const EQUIP_CARD: (f32, f32, f32, f32) = (LEFT_X, WINDOW.1 + 48.0, LEFT_W, 218.0);
pub const STATS_CARD: (f32, f32, f32, f32) = (LEFT_X, WINDOW.1 + 274.0, LEFT_W, 82.0);
pub const GOLD_CARD: (f32, f32, f32, f32) = (LEFT_X, WINDOW.1 + 364.0, LEFT_W, 24.0);

pub const VENDING: (f32, f32, f32, f32) = (LEFT_X + 1.0, WINDOW.1 + 396.0, 73.0, 22.0);
pub const LOCK: (f32, f32, f32, f32) = (LEFT_X + 78.0, WINDOW.1 + 396.0, 73.0, 22.0);
pub const SECRET_REALM_BTN: (f32, f32, f32, f32) = (LEFT_X + 1.0, WINDOW.1 + 424.0, 150.0, 22.0);

pub const SEGMENT_BAR: (f32, f32, f32, f32) = (RIGHT_X, WINDOW.1 + 48.0, RIGHT_W, 24.0);

/// Paper-doll slot size (`34×34`, `shrink(1.5)` -> `31×31` effective).
pub const EQUIP_SLOT_SIZE: f32 = 34.0;

/// 10 native equipment slots arranged in the EXACT original 4-column staggered
/// paper-doll formation from `panel-inventory_f000.png`:
///
/// ```text
///   Col 0 (+3)      Col 1 (+39)     Col 2 (+75)     Col 3 (+111)
///                   [ 武器 ]        [ 头盔 ]
///   [ 宠物 ]                                        [ 戒指 ]
///                   [ 衣服 ]        [ 项链 ]
///   [ 坐骑 ]                                        [ 戒指 ]
///                   [ 靴子 ]        [ 护腕 ]
/// ```
pub const EQUIPMENT: [(f32, f32, EquipSlot); 10] = [
    (LEFT_X + 75.0, WINDOW.1 + 74.0, EquipSlot::Head),
    (LEFT_X + 75.0, WINDOW.1 + 122.0, EquipSlot::Body),
    (LEFT_X + 111.0, WINDOW.1 + 98.0, EquipSlot::Ring1),
    (LEFT_X + 111.0, WINDOW.1 + 146.0, EquipSlot::Ring2),
    (LEFT_X + 75.0, WINDOW.1 + 170.0, EquipSlot::Wrist),
    (LEFT_X + 39.0, WINDOW.1 + 122.0, EquipSlot::Robe),
    (LEFT_X + 39.0, WINDOW.1 + 170.0, EquipSlot::Foot),
    (LEFT_X + 39.0, WINDOW.1 + 74.0, EquipSlot::Weapon),
    (LEFT_X + 3.0, WINDOW.1 + 146.0, EquipSlot::Mount),
    (LEFT_X + 3.0, WINDOW.1 + 98.0, EquipSlot::Pet),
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

pub const ATTRIBUTES: [(f32, f32, f32, f32, &'static str); 6] = [
    (LEFT_X + 8.0, STATS_CARD.1 + 21.0, 64.0, 17.0, "物攻"),
    (LEFT_X + 80.0, STATS_CARD.1 + 21.0, 64.0, 17.0, "物防"),
    (LEFT_X + 8.0, STATS_CARD.1 + 40.0, 64.0, 17.0, "法攻"),
    (LEFT_X + 80.0, STATS_CARD.1 + 40.0, 64.0, 17.0, "法防"),
    (LEFT_X + 8.0, STATS_CARD.1 + 59.0, 64.0, 17.0, "命中"),
    (LEFT_X + 80.0, STATS_CARD.1 + 59.0, 64.0, 17.0, "闪避"),
];

/// Enlarged 5-column × 3-row (15 slots/page) antique-bronze item bag grid
/// (`50×50` slots, `47×47` effective icon — +203% icon area vs legacy 27×27!).
pub fn bag(index: usize) -> (f32, f32, f32, f32) {
    let col = (index % 5) as f32;
    let row = (index / 5) as f32;
    (
        RIGHT_X + 7.0 + col * 58.0,
        WINDOW.1 + 150.0 + row * 54.0,
        50.0,
        50.0,
    )
}

/// Enlarged 5-column equipment bag icon grid (`52×52` slots, `49×49` effective
/// icon — +108% icon area vs legacy 34×34!).
pub fn equip_grid(index: usize, top_y: f32) -> (f32, f32, f32, f32) {
    let col = (index % 5) as f32;
    let row = (index / 5) as f32;
    (
        RIGHT_X + 6.0 + col * 58.0,
        top_y + row * 56.0,
        52.0,
        52.0,
    )
}
