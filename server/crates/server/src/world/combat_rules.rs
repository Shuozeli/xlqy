//! Source combat rules that the Windows client evaluated locally and the
//! server merely accepted. The web client is not trusted with them, so the
//! map owns the same decisions on its one-second AI pass.

use super::{
    player_entity_id, MapInstance, NpcAggroHit, NpcAggroTargetSnapshot, NpcAttackKind,
    NpcPlayerSnapshot,
};
use std::collections::HashMap;
use xlqy3_shared::models::{EntityKind, NpcInstance, NpcTargetKind};

/// `KmObj::GetDistance` (blade2/src/KmObj.cpp:493-504) truncates
/// `sqrt(dx² + 4·dy²)`; `KmNpc::ProcessAI` aggroes at `<= 200`
/// (blade2/src/KmNpc.cpp:983, 992, 1001).
pub(crate) const SOURCE_CLIENT_AGGRO_DISTANCE: i64 = 200;
/// `攻击半径` of the selected monster `.chr` files: 554 of the 588 monster
/// characters that set it use 64 (`KmNpc::Load`, blade2/src/KmNpc.cpp:68).
/// The exported template does not yet carry the per-file value.
pub(crate) const SOURCE_MONSTER_ATTACK_RANGE: i32 = 64;
/// `m_Radius` of the struck object: `KmMpc` (players, blade2/src/KmMpc.cpp:38)
/// and `KmPet`/`KmSummon` (KmPet.cpp:35, KmSummon.cpp:35).
pub(crate) const SOURCE_PLAYER_RADIUS: i32 = 40;
pub(crate) const SOURCE_OWNED_RADIUS: i32 = 32;

/// Truncated source ellipse distance used by the client aggro scan.
pub(crate) fn source_client_distance(ax: u16, ay: u16, bx: u16, by: u16) -> i64 {
    let dx = i64::from(ax) - i64::from(bx);
    let dy = i64::from(ay) - i64::from(by);
    let squared = dx * dx + dy * dy * 4;
    if squared > 0 {
        (squared as f64).sqrt() as i64
    } else {
        0
    }
}

/// `KmNpc::BeAttacked` geometry (blade2/src/KmNpc.cpp:1666-1673): the victim
/// must lie in the attacker's current facing and inside
/// `X <= AttackRange + Radius`, `Y <= (AttackRange + Radius) / 2`.
pub(crate) fn source_swing_reaches(npc: &NpcInstance, x: u16, y: u16, radius: i32) -> bool {
    let facing = crate::movement::source_direction_from_vector(
        i32::from(x) - i32::from(npc.x),
        i32::from(y) - i32::from(npc.y),
    );
    let range = SOURCE_MONSTER_ATTACK_RANGE + radius;
    facing == npc.direction
        && i32::from(npc.x.abs_diff(x)) <= range
        && i32::from(npc.y.abs_diff(y)) <= range / 2
}

/// Every client runs `KmNpc::OnAttack` for a visible monster swing and checks
/// its own character, pet, and summon (blade2/src/KmNpc.cpp:766-775). Each
/// struck object that is not the monster's own target reports
/// `SendSpcBeAttack`/`SendPetBeAttack`/`SendSummonBeAttack`
/// (KmNpc.cpp:1695-1712), which the server applies like any monster hit
/// (`RecvSpcBeAttack`, GameServer GameMain.cpp:4631-4655). The primary target
/// already receives the server-scheduled hurt, so it is excluded here.
pub(super) fn source_swing_bystander_hits(
    npc: &NpcInstance,
    map_name: &str,
    primary_entity_id: &str,
    players: &HashMap<String, NpcPlayerSnapshot>,
    owned_targets: &[NpcAggroTargetSnapshot],
) -> Vec<NpcAggroHit> {
    let mut names: Vec<&String> = players.keys().collect();
    names.sort();
    let mut hits = Vec::new();
    let hit =
        |target_player: &str, kind: NpcTargetKind, entity_id: String, x: u16, y: u16| NpcAggroHit {
            map_id: map_name.to_string(),
            npc_id: npc.id.clone(),
            npc_name: npc.template.name.clone(),
            target_player: target_player.to_string(),
            target_kind: kind,
            target_entity_id: entity_id,
            attack_kind: NpcAttackKind::Physical,
            ability: xlqy3_shared::tr!("普通攻击").into(),
            target_origin_x: x,
            target_origin_y: y,
        };
    for name in names {
        let player = &players[name];
        if player.map != map_name || player.dead || player.life <= 0 {
            continue;
        }
        let entity_id = player_entity_id(&player.name);
        if entity_id != primary_entity_id
            && !player.hidden
            && source_swing_reaches(npc, player.x, player.y, SOURCE_PLAYER_RADIUS)
        {
            hits.push(hit(
                &player.name,
                NpcTargetKind::Player,
                entity_id,
                player.x,
                player.y,
            ));
        }
        for owned in owned_targets.iter().filter(|owned| {
            owned.owner_name == player.name
                && owned.life > 0
                && owned.entity_id != primary_entity_id
        }) {
            if source_swing_reaches(npc, owned.x, owned.y, SOURCE_OWNED_RADIUS) {
                hits.push(hit(
                    &player.name,
                    owned.target_kind,
                    owned.entity_id.clone(),
                    owned.x,
                    owned.y,
                ));
            }
        }
    }
    hits
}

impl MapInstance {
    /// Selected client one-second aggro (`KmNpc::ProcessAI`,
    /// blade2/src/KmNpc.cpp:976-1010): an untargeted `ACT_INIT` monster takes
    /// the local character when it is alive and not transparent, otherwise
    /// that character's living pet, otherwise its summon, at source distance
    /// `<= 200`. The server accepts the report for an untargeted monster
    /// (`RecvNpcAttackSpc`/`Pet`/`Summon`, GameMain.cpp:4574-4602,
    /// 12455-12500); the player report is refused for a GM-hidden sender or
    /// outside 200×200. This runs every second in addition to the ten-second
    /// `FindNpcAttackSpc` scan (GameMain.cpp:12179-12183, 18730-18753).
    pub(super) fn acquire_npcs_by_client_aggro(
        &mut self,
        players: &[NpcPlayerSnapshot],
    ) -> Vec<String> {
        let owned: Vec<(String, NpcTargetKind, u16, u16)> = self
            .npcs
            .iter()
            .filter(|npc| !npc.owner_name.is_empty() && npc.hp > 0)
            .filter_map(|npc| {
                let kind = match npc.entity_kind {
                    EntityKind::Pet => NpcTargetKind::Pet,
                    EntityKind::Summon => NpcTargetKind::Summon,
                    _ => return None,
                };
                Some((npc.owner_name.clone(), kind, npc.x, npc.y))
            })
            .collect();
        let mut acquired = Vec::new();
        for npc in &mut self.npcs {
            if npc.entity_kind != EntityKind::Enemy
                || npc.source_action != 2
                || !npc.is_alive()
                || !npc.target_player.is_empty()
            {
                continue;
            }
            for player in players
                .iter()
                .filter(|player| player.map == self.name && !player.dead)
            {
                let near = |x: u16, y: u16| {
                    source_client_distance(npc.x, npc.y, x, y) <= SOURCE_CLIENT_AGGRO_DISTANCE
                };
                let target_kind = if !player.hidden && near(player.x, player.y) {
                    Some(NpcTargetKind::Player)
                } else {
                    [NpcTargetKind::Pet, NpcTargetKind::Summon]
                        .into_iter()
                        .find(|kind| {
                            owned.iter().any(|(owner, owned_kind, x, y)| {
                                owner == &player.name && owned_kind == kind && near(*x, *y)
                            })
                        })
                };
                if let Some(target_kind) = target_kind {
                    npc.target_player.clone_from(&player.name);
                    npc.target_kind = target_kind;
                    npc.active_ai = true;
                    acquired.push(npc.id.clone());
                    break;
                }
            }
        }
        acquired
    }
}

#[cfg(test)]
#[path = "combat_rules_tests.rs"]
mod tests;
