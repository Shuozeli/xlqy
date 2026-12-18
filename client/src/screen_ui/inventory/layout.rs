use xlqy_core::EquipSlot;

/// Standalone VisionOS Dark Glass Lite sheet for XLQY 3.0 Inventory & Equipment,
/// cleanly docked right of the 320px left-side panels (`Shop`, `Storage`, `Character`)
/// and clear of the 18px top status bar and 535px bottom HUD (zero overlap).
pub const WINDOW: (f32, f32, f32, f32) = (324.0, 22.0, 470.0, 496.0);

pub const LEFT_X: f32 = WINDOW.0 + 10.0;
pub const LEFT_W: f32 = 142.0;

pub const RIGHT_X: f32 = LEFT_X + LEFT_W + 10.0;
pub const RIGHT_W: f32 = WINDOW.0 + WINDOW.2 - 10.0 - RIGHT_X;

pub const EQUIP_CARD: (f32, f32, f32, f32) = (LEFT_X, WINDOW.1 + 54.0, LEFT_W, 240.0);
pub const STATS_CARD: (f32, f32, f32, f32) = (LEFT_X, WINDOW.1 + 300.0, LEFT_W, 88.0);
pub const GOLD_CARD: (f32, f32, f32, f32) = (LEFT_X, WINDOW.1 + 394.0, LEFT_W, 30.0);

pub const VENDING: (f32, f32, f32, f32) = (LEFT_X, WINDOW.1 + 430.0, 68.0, 24.0);
pub const LOCK: (f32, f32, f32, f32) = (LEFT_X + 74.0, WINDOW.1 + 430.0, 68.0, 24.0);
pub const SORT: (f32, f32, f32, f32) = (LEFT_X, WINDOW.1 + 460.0, 68.0, 24.0);
pub const SECRET_REALM_BTN: (f32, f32, f32, f32) = (LEFT_X + 74.0, WINDOW.1 + 460.0, 68.0, 24.0);

pub const SEGMENT_BAR: (f32, f32, f32, f32) = (RIGHT_X, WINDOW.1 + 54.0, RIGHT_W, 28.0);

/// 10 native equipment slots arranged in a centered 2-column × 5-row grouped card.
pub const EQUIPMENT: [(f32, f32, EquipSlot, &'static str); 10] = [
    (LEFT_X + 20.0, EQUIP_CARD.1 + 24.0, EquipSlot::Weapon, "武器"),
    (LEFT_X + 86.0, EQUIP_CARD.1 + 24.0, EquipSlot::Head, "头盔"),
    (LEFT_X + 20.0, EQUIP_CARD.1 + 66.0, EquipSlot::Body, "衣服"),
    (LEFT_X + 86.0, EQUIP_CARD.1 + 66.0, EquipSlot::Robe, "法袍"),
    (LEFT_X + 20.0, EQUIP_CARD.1 + 108.0, EquipSlot::Wrist, "护腕"),
    (LEFT_X + 86.0, EQUIP_CARD.1 + 108.0, EquipSlot::Foot, "鞋子"),
    (LEFT_X + 20.0, EQUIP_CARD.1 + 150.0, EquipSlot::Ring1, "左戒"),
    (LEFT_X + 86.0, EQUIP_CARD.1 + 150.0, EquipSlot::Ring2, "右戒"),
    (LEFT_X + 20.0, EQUIP_CARD.1 + 192.0, EquipSlot::Pet, "宠物"),
    (LEFT_X + 86.0, EQUIP_CARD.1 + 192.0, EquipSlot::Mount, "坐骑"),
];

pub const ATTRIBUTES: [(f32, f32, f32, f32, &'static str); 6] = [
    (LEFT_X + 8.0, STATS_CARD.1 + 24.0, 60.0, 18.0, "物攻"),
    (LEFT_X + 74.0, STATS_CARD.1 + 24.0, 60.0, 18.0, "物防"),
    (LEFT_X + 8.0, STATS_CARD.1 + 44.0, 60.0, 18.0, "法攻"),
    (LEFT_X + 74.0, STATS_CARD.1 + 44.0, 60.0, 18.0, "法防"),
    (LEFT_X + 8.0, STATS_CARD.1 + 64.0, 60.0, 18.0, "命中"),
    (LEFT_X + 74.0, STATS_CARD.1 + 64.0, 60.0, 18.0, "闪避"),
];

/// Interactive 8-column rounded glass item grid (3 rows visible = 24 slots,
/// backed by paging or infinite server stacks below).
pub fn bag(index: usize) -> (f32, f32, f32, f32) {
    let col = (index % 8) as f32;
    let row = (index / 8) as f32;
    (
        RIGHT_X + col * 37.25,
        WINDOW.1 + 162.0 + row * 39.0,
        35.0,
        35.0,
    )
}
