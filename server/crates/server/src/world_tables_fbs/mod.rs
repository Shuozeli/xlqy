//! Pure in-memory FlatBuffers decoders for `data/world_tables.fbs` (`"XWT1"`).
//!
//! Performs zero filesystem I/O and holds zero locks, keeping `game_thread_ratchet`
//! green. Callers read `data/world_tables.fbs` at startup and pass `&[u8]` here.

pub(crate) mod crafting;
pub(crate) mod crafting_extras;
pub(crate) mod declarations;
pub(crate) mod equipment;
pub(crate) mod gifts_calendar;
pub(crate) mod goals_gifts;
pub(crate) mod items_shops;
pub(crate) mod loot_scripts;
pub(crate) mod monsters;
pub(crate) mod pets_mounts;
pub(crate) mod trials;
pub(crate) mod world_maps;
pub(crate) mod world_passability;

#[cfg(test)]
mod tests;

use anyhow::{bail, Result};
use xlqy3_shared::models::{EntityInteraction, EntityKind};
use xlqy3_shared::world_tables_fb as fb;
use xlqy3_shared::wu_xing::WuXing;

use crate::reward_grant::RewardEntry;

pub(crate) const WORLD_TABLES_FILE: &str = "world_tables.fbs";

pub(crate) fn verify(bytes: &[u8]) -> Result<fb::WorldTables<'_>> {
    xlqy3_shared::world_tables_fb::verify_world_tables(bytes).map_err(anyhow::Error::msg)
}

pub(crate) fn opt_str(v: Option<&str>) -> String {
    v.unwrap_or_default().to_owned()
}

pub(crate) fn str_vec(
    v: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&str>>>,
) -> Vec<String> {
    v.map(|vec| vec.iter().map(str::to_owned).collect())
        .unwrap_or_default()
}

pub(crate) fn pool_str<'a>(
    pool: &flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>,
    idx: u32,
) -> Result<&'a str> {
    let i = idx as usize;
    if i >= pool.len() {
        bail!("world_tables string pool index {idx} out of bounds ({})", pool.len());
    }
    Ok(pool.get(i))
}

pub(crate) fn decode_entity_kind(k: fb::EntityKindStorage) -> EntityKind {
    match k {
        fb::EntityKindStorage::Player => EntityKind::Player,
        fb::EntityKindStorage::FriendlyNpc => EntityKind::FriendlyNpc,
        fb::EntityKindStorage::TaskObject => EntityKind::TaskObject,
        fb::EntityKindStorage::Enemy => EntityKind::Enemy,
        fb::EntityKindStorage::Pet => EntityKind::Pet,
        fb::EntityKindStorage::Summon => EntityKind::Summon,
        _ => EntityKind::Unspecified,
    }
}

pub(crate) fn decode_entity_interaction(i: fb::EntityInteractionStorage) -> EntityInteraction {
    match i {
        fb::EntityInteractionStorage::Talk => EntityInteraction::Talk,
        fb::EntityInteractionStorage::PassiveAttack => EntityInteraction::PassiveAttack,
        fb::EntityInteractionStorage::ActiveAttack => EntityInteraction::ActiveAttack,
        fb::EntityInteractionStorage::Item => EntityInteraction::Item,
        fb::EntityInteractionStorage::Dig => EntityInteraction::Dig,
        fb::EntityInteractionStorage::Gather => EntityInteraction::Gather,
        _ => EntityInteraction::Unspecified,
    }
}

pub(crate) fn decode_wu_xing(w: fb::WuXingStorage) -> WuXing {
    match w {
        fb::WuXingStorage::None => WuXing::None,
        fb::WuXingStorage::Metal => WuXing::Metal,
        fb::WuXingStorage::Wood => WuXing::Wood,
        fb::WuXingStorage::Water => WuXing::Water,
        fb::WuXingStorage::Fire => WuXing::Fire,
        fb::WuXingStorage::Earth => WuXing::Earth,
        _ => WuXing::Unspecified,
    }
}

pub(crate) fn decode_quad(q: Option<&fb::QuadI32>) -> [[i32; 2]; 4] {
    let Some(q) = q else {
        return [[0, 0]; 4];
    };
    [
        [q.x0(), q.y0()],
        [q.x1(), q.y1()],
        [q.x2(), q.y2()],
        [q.x3(), q.y3()],
    ]
}

pub(crate) fn decode_reward(r: fb::RewardEntryTable<'_>) -> Result<RewardEntry> {
    Ok(match r.kind() {
        fb::RewardKind::Numen => RewardEntry::Numen {
            amount: r.amount_i32(),
        },
        fb::RewardKind::Gold => RewardEntry::Gold {
            amount: r.amount_u64(),
        },
        fb::RewardKind::Yuanbao => RewardEntry::Yuanbao {
            amount: r.amount_u64(),
        },
        fb::RewardKind::Item => RewardEntry::Item {
            name: opt_str(r.text()),
            count: r.count_u32(),
        },
        fb::RewardKind::RandomInlayGem => RewardEntry::RandomInlayGem {
            count: r.count_u32(),
        },
        fb::RewardKind::Title => RewardEntry::Title {
            title: opt_str(r.text()),
        },
        other => bail!("unknown RewardKind {:?}", other),
    })
}

pub(crate) fn decode_rewards(
    v: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::RewardEntryTable<'_>>>>,
) -> Result<Vec<RewardEntry>> {
    let Some(vec) = v else {
        return Ok(Vec::new());
    };
    vec.iter().map(decode_reward).collect()
}
