//! Assistant world-activity kinds, in the original form's row order.

pub const ACTIVITY_PICKUP: u8 = 0;
pub const ACTIVITY_SKIN: u8 = 1;
pub const ACTIVITY_GATHER: u8 = 2;
pub const ACTIVITY_MINE: u8 = 3;
pub const ACTIVITY_COMBAT: u8 = 4;

pub const ACTIVITY_ORDER: [(u8, &str); 5] = [
    (ACTIVITY_PICKUP, "自动拾取"),
    (ACTIVITY_SKIN, "自动剥取"),
    (ACTIVITY_GATHER, "自动采集"),
    (ACTIVITY_MINE, "自动挖矿"),
    (ACTIVITY_COMBAT, "自动打怪"),
];
