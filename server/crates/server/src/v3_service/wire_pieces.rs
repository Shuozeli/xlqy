//! The pieces of 3.0's own bag as the client holds them. A bag has no limit,
//! so this is the large part of the state.

use super::*;

/// One piece as it is sent.
pub(crate) fn wire_piece(piece: &V3EquipmentItem, now_ms: u64) -> V3EquipItemWire {
    let (enchant_label, enchant_remaining_secs) = piece
        .temp_enchant
        .as_ref()
        .filter(|enchant| enchant.expires_at_ms > now_ms)
        .map(|enchant| {
            (
                format!("24h {} +{}{}", enchant.label, enchant.value, enchant.unit),
                (enchant.expires_at_ms - now_ms) / 1_000,
            )
        })
        .unwrap_or_default();
    V3EquipItemWire {
        item_uid: piece.item_uid,
        name: piece.name.clone(),
        slot_kind: piece.slot_kind,
        tier: piece.tier as u8,
        affixes: piece
            .affixes
            .iter()
            .map(|affix| V3AffixWire {
                stat_id: affix.id.clone(),
                label: format!("{} +{}{}", affix.label, affix.value, affix.unit),
                value: affix.value,
                gold: affix.is_gold,
            })
            .collect(),
        enchant_label,
        enchant_remaining_secs,
        level: piece.level,
        enhance_stars: piece.enhance_stars,
    }
}

/// A number that changes with the piece, to find what is new in a large bag
/// without building or comparing its texts: the names of a piece never change
/// without its numbers.
pub(crate) fn piece_stamp(piece: &V3EquipmentItem, now_ms: u64) -> u64 {
    // FNV-1a over whole words.
    let mut stamp = 0xcbf2_9ce4_8422_2325_u64;
    let mut add = |word: u64| {
        stamp = (stamp ^ word).wrapping_mul(0x0000_0100_0000_01b3);
        stamp ^= stamp >> 29;
    };
    add(piece.item_uid);
    add(u64::from(piece.level) << 24
        | u64::from(piece.enhance_stars) << 16
        | u64::from(piece.slot_kind) << 8
        | piece.tier as u64);
    for affix in &piece.affixes {
        add(u64::from(affix.value as u32) << 1 | u64::from(affix.is_gold));
    }
    let enchant = piece.temp_enchant.as_ref();
    add(enchant
        .filter(|enchant| enchant.expires_at_ms > now_ms)
        .map_or(0, |enchant| enchant.expires_at_ms));
    stamp
}

impl V3RuntimeService {
    /// The pieces in `name`'s own 3.0 bag, in their order.
    pub(crate) fn pieces(&self, name: &str) -> &[V3EquipmentItem] {
        self.players
            .get(name)
            .map_or(&[][..], |record| record.bag.equip_bag.as_slice())
    }

    /// The stacks in `name`'s own 3.0 bag that have not moved on yet.
    pub(crate) fn stacks(&self, name: &str) -> &[xlqy3_shared::v3::bag::V3StackItem] {
        self.players
            .get(name)
            .map_or(&[][..], |record| record.bag.item_bag.as_slice())
    }
}
