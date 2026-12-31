//! What the pet does while there is something to fight, and whom the monsters
//! strike: looked at once a second.
#![cfg(test)]

use super::player::Sim;
use xlqy3_shared::models::{EntityKind, EntityState, NpcInstance, NpcTargetKind};

#[derive(Debug, Clone, Default)]
pub(super) struct PetWatch {
    /// Seconds with a monster to fight near the player.
    pub fights: u32,
    pub strikes: u32,
    pub runs: u32,
    /// It has a target and does nothing about it.
    pub stands: u32,
    pub no_target: u32,
    pub fallen: u32,
    /// Monsters after the player and after his companions, added up.
    pub after_player: u32,
    pub after_companions: u32,
}

impl PetWatch {
    pub(super) async fn look(&mut self, sim: &Sim) {
        let player = &sim.hero.player;
        let world = sim.world.lease().await;
        let Some(map) = world.maps.get(&player.map).filter(|_| !player.dead) else {
            return;
        };
        let near: Vec<&NpcInstance> = map
            .npcs
            .iter()
            .filter(|npc| {
                npc.entity_kind == EntityKind::Enemy
                    && npc.is_alive()
                    && npc.state != EntityState::Dead
                    && npc.x.abs_diff(player.x) <= 400
                    && npc.y.abs_diff(player.y) <= 300
            })
            .collect();
        let helper = world
            .assistant_runtimes
            .get(&player.name)
            .and_then(|runtime| runtime.target.as_ref())
            .map_or("", |target| &target.entity_id);
        let attacked = [&player.basic_attack_target, &player.combat_object, helper];
        let (companions, me) = near
            .iter()
            .filter(|npc| npc.target_player == player.name)
            .partition::<Vec<&NpcInstance>, _>(|npc| npc.target_kind != NpcTargetKind::Player);
        self.after_player += me.len() as u32;
        self.after_companions += companions.len() as u32;
        if me.len() + companions.len() == 0
            && !near.iter().any(|npc| attacked.contains(&npc.id.as_str()))
        {
            return;
        }
        self.fights += 1;
        let pet = map
            .npcs
            .iter()
            .find(|npc| npc.entity_kind == EntityKind::Pet && npc.owner_name == player.name)
            .filter(|pet| pet.is_alive() && pet.state != EntityState::Dead);
        *match pet {
            None => &mut self.fallen,
            Some(pet) if pet.state == EntityState::Attack => &mut self.strikes,
            Some(pet) if pet.owned_target_id.is_empty() => &mut self.no_target,
            Some(pet) if pet.state == EntityState::Run => &mut self.runs,
            Some(_) => &mut self.stands,
        } += 1;
    }
}
