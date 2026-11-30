//! Kind-11 restore floor (docs/potion-scaling-design.md).
//!
//! The server stays authoritative; this mirrors its formula so the hover
//! hint can show what one use restores for the viewing character. The
//! percentages arrive in the FlatBuffers item catalogue (`SnapItemDef`).
use crate::world::{CharSnap, ItemDef};

const BASIS_POINTS: i64 = 10_000;

/// One restored resource: the source flat value, the declared percentage and
/// the amount one use restores at the character's current maximum.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ScaledRestore {
    pub flat: i64,
    pub pct_bp: u16,
    pub amount: i64,
}

/// `max(flat, floor(pool_max × pct_bp / 10000))`; non-restoring resources and
/// a zero percentage keep the flat value.
pub fn scaled_amount(flat: i64, pool_max: i64, pct_bp: u16) -> i64 {
    if flat <= 0 || pct_bp == 0 {
        return flat;
    }
    flat.max(pool_max.max(0).saturating_mul(i64::from(pct_bp)) / BASIS_POINTS)
}

/// `[life, thew, mana]` of `def` for the character's current maxima.
pub fn scaled_restores(def: &ItemDef, ch: &CharSnap) -> [ScaledRestore; 3] {
    let flats = [def.stats.life, def.stats.thew, def.stats.mana];
    let maxima = [ch.life[1], ch.thew[1], ch.mana[1]];
    std::array::from_fn(|index| ScaledRestore {
        flat: flats[index],
        pct_bp: def.restore_pct_bp[index],
        amount: scaled_amount(flats[index], maxima[index], def.restore_pct_bp[index]),
    })
}

#[cfg(test)]
#[path = "restore_tests.rs"]
mod tests;
