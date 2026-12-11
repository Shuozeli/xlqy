//! Ctrl+left-click forced attack (强制攻击) victim choice.
//!
//! The original client runs `m_Spc.DoCommand(NPC_ATTACK, X, Y, GmRandom(13,
//! 14))` on a ground click with Ctrl held and nothing selected, or plain
//! `NPC_ATTACK` while transformed (GameClient GameMain.cpp:736-744).
//! `KmNpc::DoAttack` faces the snapped cell and sends `SendSpcAttack`
//! without an object (blade2/src/KmNpc.cpp:319-370). At the hit frame
//! `KmNpcList::OnAttack` gives the swing to the first monster that
//! `KmNpc::BeAttacked` accepts: alive, attackable, in the swing's facing
//! direction and inside the melee box (KmNpcList.cpp:94-106,
//! KmNpc.cpp:1647-1720). A player standing there is hit only when the PK
//! rules allow it (`IsCanPk` in the victim's `BeAttacked`).
//!
//! The server owns that choice: monsters first, then players, and each
//! player candidate passes the single PvP gate [`crate::combat::can_damage`]
//! (through [`World::player_can_damage_player`]). The nearest candidate wins.

use super::{player_entity_id, World};
use xlqy3_shared::models::PlayerState;

impl World {
    /// The victim a forced swing facing `direction` would hit, if any.
    pub(crate) fn forced_attack_victim(
        &self,
        attacker: &PlayerState,
        direction: u8,
    ) -> Option<String> {
        let faces = |x: u16, y: u16| {
            crate::movement::source_direction_from_vector(
                i32::from(x) - i32::from(attacker.location.x),
                i32::from(y) - i32::from(attacker.location.y),
            ) == direction
        };
        let distance = |x: u16, y: u16| {
            u32::from(x.abs_diff(attacker.location.x)) + u32::from(y.abs_diff(attacker.location.y))
        };
        let monster = self.maps.get(&attacker.location.map).and_then(|map| {
            map.npcs
                .iter()
                .filter(|npc| {
                    self.validate_basic_attack_target(
                        &attacker.location.map,
                        attacker.location.x,
                        attacker.location.y,
                        &npc.id,
                    )
                    .is_ok()
                        && faces(npc.x, npc.y)
                })
                .min_by_key(|npc| distance(npc.x, npc.y))
                .map(|npc| npc.id.clone())
        });
        if monster.is_some() {
            return monster;
        }
        self.online
            .values()
            .filter(|victim| {
                victim.location.map == attacker.location.map && victim.name != attacker.name
            })
            .filter(|victim| {
                let id = player_entity_id(&victim.name);
                self.validate_basic_player_target(
                    &attacker.location.map,
                    attacker.location.x,
                    attacker.location.y,
                    &id,
                )
                .is_ok()
                    && faces(victim.location.x, victim.location.y)
                    && self.player_can_damage_player(attacker, victim)
            })
            .min_by_key(|victim| distance(victim.location.x, victim.location.y))
            .map(|victim| player_entity_id(&victim.name))
    }
}

#[cfg(test)]
#[path = "forced_attack_tests.rs"]
mod tests;
