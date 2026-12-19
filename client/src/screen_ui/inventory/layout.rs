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

pub const VENDING: (f32, f32, f32, f32) = (LEFT_X + 1.0, WINDOW.1 + 439.0, 71.0, 19.0);
pub const LOCK: (f32, f32, f32, f32) = (LEFT_X + 76.0, WINDOW.1 + 439.0, 71.0, 19.0);
pub const SORT: (f32, f32, f32, f32) = (LEFT_X + 1.0, WINDOW.1 + 461.0, 71.0, 19.0);
pub const SECRET_REALM_BTN: (f32, f32, f32, f32) = (LEFT_X + 76.0, WINDOW.1 + 461.0, 71.0, 19.0);

pub const SEGMENT_BAR: (f32, f32, f32, f32) = (RIGHT_X, WINDOW.1 + 89.0, RIGHT_W, 24.0);

/// 10 native equipment slots arranged in the EXACT original 4-column staggered
/// paper-doll formation from `panel-inventory_f000.png` (`main:layout.rs`):
///
/// ```text
///   Col 0 (x+4)     Col 1 (x+40)    Col 2 (x+76)    Col 3 (x+112)
///                   [ 武器 ]        [ 头盔 ]
///   [ 宠物 ]                                        [ 戒指 ]
///                   [ 衣服 ]        [ 项链 ]
///   [ 坐骑 ]                                        [ 戒指 ]
///                   [ 靴子 ]        [ 护腕 ]
/// ```
///
/// Server slot-kind truth (`server/crates/server/src/equipment.rs`):
/// 0=Head(头盔), 1=Body/Adorn(项链), 2/3=Ring1/Ring2(戒指), 4=Wrist(护腕),
/// 5=Robe/Cloth(衣服), 6=Foot(靴子), 7=Weapon(武器), 8=Mount(坐骑), 9=Pet(宠物).
pub const EQUIPMENT: [(f32, f32, EquipSlot); 10] = [
    (LEFT_X + 76.0, WINDOW.1 + 136.0, EquipSlot::Head),
    (LEFT_X + 76.0, WINDOW.1 + 182.0, EquipSlot::Body),
    (LEFT_X + 112.0, WINDOW.1 + 159.0, EquipSlot::Ring1),
    (LEFT_X + 112.0, WINDOW.1 + 205.0, EquipSlot::Ring2),
    (LEFT_X + 76.0, WINDOW.1 + 228.0, EquipSlot::Wrist),
    (LEFT_X + 40.0, WINDOW.1 + 182.0, EquipSlot::Robe),
    (LEFT_X + 40.0, WINDOW.1 + 228.0, EquipSlot::Foot),
    (LEFT_X + 40.0, WINDOW.1 + 136.0, EquipSlot::Weapon),
    (LEFT_X + 4.0, WINDOW.1 + 205.0, EquipSlot::Mount),
    (LEFT_X + 4.0, WINDOW.1 + 159.0, EquipSlot::Pet),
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
    (LEFT_X + 8.0, STATS_CARD.1 + 19.0, 62.0, 16.0, "物攻"),
    (LEFT_X + 78.0, STATS_CARD.1 + 19.0, 62.0, 16.0, "物防"),
    (LEFT_X + 8.0, STATS_CARD.1 + 36.0, 62.0, 16.0, "法攻"),
    (LEFT_X + 78.0, STATS_CARD.1 + 36.0, 62.0, 16.0, "法防"),
    (LEFT_X + 8.0, STATS_CARD.1 + 53.0, 62.0, 16.0, "命中"),
    (LEFT_X + 78.0, STATS_CARD.1 + 53.0, 62.0, 16.0, "闪避"),
];

/// Interactive 6-column × 4-row (24 slots/page) antique-bronze slot grid inside
/// the main obsidian-jade vault (`rel_y: 192..335`), below the 2-row text
/// category tabs and search bar, leaving spacious room for the infinite vault below.
pub fn bag(index: usize) -> (f32, f32, f32, f32) {
    let col = (index % 6) as f32;
    let row = (index / 6) as f32;
    (
        RIGHT_X + 7.0 + col * 40.0,
        WINDOW.1 + 192.0 + row * 36.0,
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
