//! How the ring of sixteen prizes looks. The phone reads this file too.

use xlqy_core::v3_ui::GachaTier;

use super::state::GachaWheelState;

/// Red, green, blue and opacity.
pub type Rgba = [u8; 4];

/// Clockwise 16 perimeter `(row, col)` coordinates on the 5×5 stage grid.
pub const GRID_POS: [(usize, usize); 16] = [
    (0, 0),
    (0, 1),
    (0, 2),
    (0, 3),
    (0, 4),
    (1, 4),
    (2, 4),
    (3, 4),
    (4, 4),
    (4, 3),
    (4, 2),
    (4, 1),
    (4, 0),
    (3, 0),
    (2, 0),
    (1, 0),
];

/// How a prize slot of the ring looks right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotLook {
    Locked,
    Passing,
    Head,
    Trail1,
    Trail2,
    Plain,
}

impl SlotLook {
    pub fn of(state: &GachaWheelState, slot: usize) -> Self {
        if state.cursor_slot == slot {
            match (state.lock_on_highlight, state.is_spinning()) {
                (true, _) => Self::Locked,
                (false, true) => Self::Passing,
                (false, false) => Self::Head,
            }
        } else if state.trail_1 == Some(slot) {
            Self::Trail1
        } else if state.trail_2 == Some(slot) {
            Self::Trail2
        } else {
            Self::Plain
        }
    }

    /// How much larger than its place the slot is drawn, on each side.
    pub fn grows(self) -> f32 {
        match self {
            Self::Locked => 3.0,
            Self::Passing | Self::Head => 2.2,
            Self::Trail1 => 1.0,
            Self::Trail2 | Self::Plain => 0.0,
        }
    }
}

/// Fill, edge and edge width of a prize slot.
pub fn slot_colors(look: SlotLook, tier: GachaTier) -> (Rgba, Rgba, f32) {
    match (look, tier) {
        (SlotLook::Locked, GachaTier::Mythic) => ([134, 96, 22, 240], [255, 246, 186, 255], 2.6),
        (SlotLook::Locked, GachaTier::Rare) => ([104, 44, 158, 236], [238, 182, 255, 255], 2.4),
        (SlotLook::Locked, GachaTier::Growth) => ([24, 78, 86, 236], [166, 246, 238, 255], 2.2),
        (SlotLook::Passing, _) => ([118, 86, 26, 232], [255, 243, 176, 255], 2.2),
        (SlotLook::Head, _) => ([68, 52, 20, 226], [255, 230, 150, 255], 1.8),
        (SlotLook::Trail1, _) => ([76, 58, 22, 212], [246, 196, 83, 210], 1.5),
        (SlotLook::Trail2, _) => ([46, 42, 24, 216], [246, 196, 83, 120], 1.1),
        (SlotLook::Plain, GachaTier::Mythic) => ([48, 36, 15, 222], [246, 196, 83, 128], 1.15),
        (SlotLook::Plain, GachaTier::Rare) => ([36, 22, 56, 222], [192, 132, 252, 118], 1.05),
        (SlotLook::Plain, GachaTier::Growth) => ([14, 34, 38, 222], [92, 184, 180, 74], 0.95),
    }
}

/// The light around the slot under the cursor.
pub fn slot_halo(look: SlotLook, tier: GachaTier) -> Option<Rgba> {
    match (look, tier) {
        (SlotLook::Locked, GachaTier::Rare) => Some([198, 144, 248, 116]),
        (SlotLook::Locked, GachaTier::Growth) => Some([104, 206, 196, 104]),
        (SlotLook::Locked | SlotLook::Passing, _) => Some([255, 218, 96, 118]),
        _ => None,
    }
}
