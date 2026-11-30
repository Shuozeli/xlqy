//! Visual presentation of a monster's `NM_NPC_MAGIC` cast.
//!
//! Source chain: `ProcessActNpcAI` picks `法术文件N`, sets `NPC_MAGIC` and
//! calls `SendNpcMagic(Npc, Map, DestX, DestY)` (GameServer GameMain.cpp
//! 19087-19110; RecvNpcAttack 19497-19520). The client's `RecvNpcMagic` copies the file into
//! `KmNpc::m_MagicFile` and calls `DoMagic(DestX, DestY, NPC_ATTACK)`
//! (GameClient GameMain.cpp 1492-1500); at frame `m_DirFrm - 3` `OnMagic`
//! creates the `KmMagic` from that skill TXT (blade2 KmNpc.cpp 811-886, `m_MagicList.New(this)` at 886), whose
//! 发出/飞行/爆炸 images are the visible spell. Damage is the separate delayed
//! `AddSpcHurt(Spc, Npc, 1, 64, File)` entry resolved one timer pass later.
//!
//! The remake carries the visible spell as the same typed `SkillPresentation`
//! a player cast uses: `Released` when the cast starts and `Retired`
//! (explode) on the one-second delayed impact boundary. The cast and geometry
//! identity are derived from the hit itself so both ends agree without new
//! fields on `NpcAggroHit`.

use super::{MapInstance, NpcAggroHit, NpcAttackKind};
use crate::skills::SkillCatalogue;
use xlqy3_shared::models::{S2cMsg, SkillPresentationKind};

/// Catalogue identity of a source `法术文件` (`\Skill\怪物\X.txt` →
/// `怪物/X`). Windows paths are case-insensitive, so a `\skill\` prefix is
/// the same directory.
pub(crate) fn npc_magic_skill_id(file: &str) -> String {
    let normalized = file.trim().replace('\\', "/");
    let mut value = normalized.trim_start_matches('/');
    if value
        .get(..6)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("skill/"))
    {
        value = &value[6..];
    }
    let mut value = value.to_string();
    if value
        .get(value.len().saturating_sub(4)..)
        .is_some_and(|suffix| suffix.eq_ignore_ascii_case(".txt"))
    {
        value.truncate(value.len() - 4);
    }
    value
}

pub(crate) fn npc_magic_cast_id(hit: &NpcAggroHit) -> String {
    format!(
        "npc-magic:{}:{}:{}:{}",
        hit.npc_id, hit.target_entity_id, hit.target_origin_x, hit.target_origin_y
    )
}

/// FNV-1a over the cast identity: the release and the retirement rebuild the
/// same random multi-region geometry from it.
fn geometry_seed(cast_id: &str) -> u64 {
    cast_id.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

struct Caster {
    x: u16,
    y: u16,
    direction: u8,
    level: u8,
}

fn presentations(
    map: &MapInstance,
    skills: &SkillCatalogue,
    hit: &NpcAggroHit,
    kind: SkillPresentationKind,
) -> Vec<S2cMsg> {
    if hit.attack_kind != NpcAttackKind::Magic {
        return Vec::new();
    }
    let skill_id = npc_magic_skill_id(&hit.ability);
    // A missing source TXT has nothing to draw (`File.Load` fails).
    let Some(template) = skills.get_by_id(&skill_id) else {
        return Vec::new();
    };
    let caster = map
        .find_npc(&hit.npc_id)
        .map(|npc| Caster {
            x: npc.x,
            y: npc.y,
            direction: npc.direction,
            level: npc.template.magic_level.max(1),
        })
        .unwrap_or(Caster {
            x: hit.target_origin_x,
            y: hit.target_origin_y,
            direction: 0,
            level: 1,
        });
    let cast_id = npc_magic_cast_id(hit);
    let seed = geometry_seed(&cast_id);
    let retired = kind == SkillPresentationKind::Retired;
    crate::skills::source_visual_release_objects(
        template.move_code,
        caster.x,
        caster.y,
        hit.target_origin_x,
        hit.target_origin_y,
        caster.direction,
        seed,
    )
    .into_iter()
    .map(|object| S2cMsg::SkillPresentation {
        kind,
        cast_id: cast_id.clone(),
        geometry_seed: seed.to_string(),
        actor_id: hit.npc_id.clone(),
        target_id: hit.target_entity_id.clone(),
        skill_id: skill_id.clone(),
        level: caster.level,
        actor_x: object.origin_x,
        actor_y: object.origin_y,
        target_x: object.destination_x,
        target_y: object.destination_y,
        direction: caster.direction,
        geometry_phase: object.geometry_phase,
        retire_x: if retired { object.destination_x } else { 0 },
        retire_y: if retired { object.destination_y } else { 0 },
        explode: retired,
        map_id: hit.map_id.clone(),
        timer_carry: 0,
        duration_ms: if retired {
            0
        } else {
            u32::try_from(object.launch_delay.as_millis()).unwrap_or(u32::MAX)
        },
    })
    .collect()
}

/// Broadcast the `Released` presentation for each magic hit the active-NPC
/// pass just started on `map`.
pub(crate) fn broadcast_released(map: &MapInstance, skills: &SkillCatalogue, hits: &[NpcAggroHit]) {
    for hit in hits.iter().filter(|hit| hit.map_id == map.name) {
        for message in presentations(map, skills, hit, SkillPresentationKind::Released) {
            map.broadcast(message);
        }
    }
}

/// Broadcast the exploding `Retired` presentation on the delayed impact
/// boundary, before the hit itself is settled.
pub(crate) fn broadcast_retired(map: &MapInstance, skills: &SkillCatalogue, hit: &NpcAggroHit) {
    for message in presentations(map, skills, hit, SkillPresentationKind::Retired) {
        map.broadcast(message);
    }
}

#[cfg(test)]
#[path = "npc_magic_presentation_tests.rs"]
mod tests;
