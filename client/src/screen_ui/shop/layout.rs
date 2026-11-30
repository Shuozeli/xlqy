pub const WINDOW: (f32, f32, f32, f32) = (0.0, 18.0, 320.0, 400.0);
pub const PANEL: (f32, f32, f32, f32) = (0.0, 18.0, 309.0, 376.0);
pub const CLOSE: (f32, f32, f32, f32) = (289.0, 28.0, 15.0, 15.0);
pub const MODE: (f32, f32, f32, f32) = (9.0, 41.0, 74.0, 20.0);
pub const IDENTIFY: (f32, f32, f32, f32) = (9.0, 361.0, 74.0, 20.0);
pub const REPAIR: (f32, f32, f32, f32) = (81.0, 361.0, 74.0, 20.0);
pub const IDENTIFY_ALL: (f32, f32, f32, f32) = (153.0, 361.0, 74.0, 20.0);
pub const REPAIR_ALL: (f32, f32, f32, f32) = (225.0, 361.0, 74.0, 20.0);

// KmItemShop::Init (ItemShop.cpp:68-82): the 藏珍阁 keeps the 物品买卖 panel
// and close button but has no service buttons; its bottom row is the 元宝
// readout. Source y is relative to the window at y=18. KmUiNode::Draw blits
// 金钱框.Img at its own 96x19 size, one row taller than the 96x18 node.
pub const CASH_GOLD_PANEL: (f32, f32, f32, f32) = (65.0, 362.0, 96.0, 19.0);
pub const CASH_GOLD_ICON: (f32, f32, f32, f32) = (67.0, 364.0, 16.0, 15.0);
pub const CASH_GOLD_TEXT: (f32, f32, f32, f32) = (89.0, 365.0, 60.0, 13.0);

pub fn source_slot(index: usize) -> (f32, f32, f32, f32) {
    (
        7.0 + (index % 8) as f32 * 37.0,
        58.0 + (index / 8) as f32 * 37.0,
        37.0,
        37.0,
    )
}

pub fn declared_slot(hud_x: i32, hud_y: i32) -> (f32, f32, f32, f32) {
    (hud_x as f32, 18.0 + hud_y as f32, 37.0, 37.0)
}
