use xlqy_core::EquipSlot;

/// Custom AI-generated classical Chinese Xianxia jade-and-gold lacquer Inventory panel,
/// cleanly docked right of the 320px left-side panels (`Shop`, `Storage`, `Character`)
/// and clear of the 18px top status bar and 535px bottom HUD (zero overlap).
/// Every sub-rect below is pixel-aligned to `art/panel_bg.jpg` (940x992 @ 2x).
pub const WINDOW: (f32, f32, f32, f32) = (324.0, 22.0, 470.0, 496.0);

pub const LEFT_X: f32 = WINDOW.0 + 17.0;
pub const LEFT_W: f32 = 148.0;

pub const RIGHT_X: f32 = WINDOW.0 + 203.0;
pub const RIGHT_W: f32 = 250.0;

pub const CLOSE_BTN: (f32, f32, f32, f32) = (WINDOW.0 + 420.0, WINDOW.1 + 28.0, 24.0, 24.0);

pub const EQUIP_CARD: (f32, f32, f32, f32) = (LEFT_X, WINDOW.1 + 91.0, LEFT_W, 204.0);
pub const STATS_CARD: (f32, f32, f32, f32) = (LEFT_X, WINDOW.1 + 312.0, LEFT_W, 71.0);
pub const GOLD_CARD: (f32, f32, f32, f32) = (LEFT_X, WINDOW.1 + 401.0, LEFT_W, 20.0);

pub const VENDING: (f32, f32, f32, f32) = (LEFT_X + 2.0, WINDOW.1 + 444.0, 33.0, 33.0);
pub const LOCK: (f32, f32, f32, f32) = (LEFT_X + 39.0, WINDOW.1 + 444.0, 33.0, 33.0);
pub const SORT: (f32, f32, f32, f32) = (LEFT_X + 76.0, WINDOW.1 + 444.0, 33.0, 33.0);
pub const SECRET_REALM_BTN: (f32, f32, f32, f32) = (LEFT_X + 113.0, WINDOW.1 + 444.0, 33.0, 33.0);

pub const SEGMENT_BAR: (f32, f32, f32, f32) = (RIGHT_X, WINDOW.1 + 89.0, RIGHT_W, 24.0);

/// 10 native equipment slots arranged in 2 flanking columns (32x32) inside the carved
/// top-left bay so the subtle Taiji Bagua watermark glows clearly in the center.
pub const EQUIPMENT: [(f32, f32, EquipSlot, &'static str); 10] = [
    (LEFT_X + 16.0, WINDOW.1 + 111.0, EquipSlot::Weapon, "武器"),
    (LEFT_X + 100.0, WINDOW.1 + 111.0, EquipSlot::Head, "头盔"),
    (LEFT_X + 16.0, WINDOW.1 + 147.0, EquipSlot::Body, "衣服"),
    (LEFT_X + 100.0, WINDOW.1 + 147.0, EquipSlot::Robe, "法袍"),
    (LEFT_X + 16.0, WINDOW.1 + 183.0, EquipSlot::Wrist, "护腕"),
    (LEFT_X + 100.0, WINDOW.1 + 183.0, EquipSlot::Foot, "鞋子"),
    (LEFT_X + 16.0, WINDOW.1 + 219.0, EquipSlot::Ring1, "左戒"),
    (LEFT_X + 100.0, WINDOW.1 + 219.0, EquipSlot::Ring2, "右戒"),
    (LEFT_X + 16.0, WINDOW.1 + 255.0, EquipSlot::Pet, "宠物"),
    (LEFT_X + 100.0, WINDOW.1 + 255.0, EquipSlot::Mount, "坐骑"),
];

pub const ATTRIBUTES: [(f32, f32, f32, f32, &'static str); 6] = [
    (LEFT_X + 8.0, STATS_CARD.1 + 19.0, 62.0, 16.0, "物攻"),
    (LEFT_X + 78.0, STATS_CARD.1 + 19.0, 62.0, 16.0, "物防"),
    (LEFT_X + 8.0, STATS_CARD.1 + 36.0, 62.0, 16.0, "法攻"),
    (LEFT_X + 78.0, STATS_CARD.1 + 36.0, 62.0, 16.0, "法防"),
    (LEFT_X + 8.0, STATS_CARD.1 + 53.0, 62.0, 16.0, "命中"),
    (LEFT_X + 78.0, STATS_CARD.1 + 53.0, 62.0, 16.0, "闪避"),
];

/// Interactive 6-column × 4-row (24 slots/page) antique-bronze slot grid inside
/// the main obsidian-jade vault (`rel_y: 186..334`), leaving spacious room for
/// the infinite icon-tile vault below (`rel_y: 342..464`).
pub fn bag(index: usize) -> (f32, f32, f32, f32) {
    let col = (index % 6) as f32;
    let row = (index / 6) as f32;
    (
        RIGHT_X + 7.0 + col * 40.0,
        WINDOW.1 + 186.0 + row * 37.0,
        34.0,
        34.0,
    )
}

/// Interactive 5-column visual equipment icon grid inside the Equipment Bag tab
/// (`top_y` shifts down cleanly when the collapsible 寻道大千 filter drawer is open).
pub fn equip_grid(index: usize, top_y: f32) -> (f32, f32, f32, f32) {
    let col = (index % 5) as f32;
    let row = (index / 5) as f32;
    (
        RIGHT_X + 6.0 + col * 48.0,
        top_y + row * 48.0,
        44.0,
        44.0,
    )
}
