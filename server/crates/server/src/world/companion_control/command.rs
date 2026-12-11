use crate::world::{chase_npc_to_position, npc_view, player_entity_id, World};
use xlqy3_shared::models::{
    EntityInteraction, EntityKind, EntityState, MotionPlanSource, PlayerState, S2cMsg,
};

#[derive(Clone, Copy)]
pub(crate) enum Order<'a> {
    Attack(&'a str),
    Move(u16, u16),
}

impl World {
    /// Bind only the authenticated player's two existing living slots. AI,
    /// passability, the 40 ms route scheduler and combat still own the result.
    pub(crate) fn control_companions(
        &mut self,
        player: &PlayerState,
        map_id: &str,
        order: Order<'_>,
    ) -> Result<usize, &'static str> {
        if player.actor.dead || player.pools.life <= 0 || map_id != player.location.map {
            return Err("invalid-owner-or-map");
        }
        if self.task_dialogues.contains_key(&player.name) {
            return Err("dialogue-active");
        }
        if !self.maps.contains_key(map_id) {
            return Err("unknown-map");
        }
        match order {
            Order::Attack(id) => {
                if !self.is_companion_combat_target(player, map_id, id) {
                    return Err("invalid-companion-target");
                }
            }
            // Source mouse clicks snap to the centers of a 64 x 32 cell.
            Order::Move(x, y) if x % 64 != 32 || y % 32 != 16 => {
                return Err("invalid-companion-destination");
            }
            Order::Move(..) => (),
        }
        let map = self.maps.get_mut(map_id).expect("validated map");
        let mut routes = Vec::new();
        let mut changed_views = Vec::new();
        let mut count = 0;
        for npc in &mut map.npcs {
            if npc.owner_name != player.name
                || !npc.is_alive()
                || npc.state == EntityState::Dead
                || !matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
            {
                continue;
            }
            count += 1;
            match order {
                Order::Attack(id) => npc.owned_target_id = id.into(),
                Order::Move(x, y) => {
                    npc.owned_target_id.clear();
                    let before = (npc.state, npc.direction);
                    let active_motion = map.npc_routes.get_mut(&npc.id);
                    if let Some(route) = chase_npc_to_position(
                        npc,
                        map_id,
                        x,
                        y,
                        &self.data.passability,
                        0,
                        0,
                        active_motion,
                    ) {
                        routes.push((npc.id.clone(), route));
                    } else if (npc.state, npc.direction) != before {
                        changed_views.push(npc_view(npc));
                    }
                }
            }
        }
        for view in changed_views {
            map.broadcast(S2cMsg::NpcChanged { npc: view });
        }
        for (id, route) in routes {
            map.install_npc_route_with_source(id, route, MotionPlanSource::Manual);
        }
        Ok(count)
    }

    /// Shared `KmNpc::ProcessAI` owner-assist object rule (`KmNpc.cpp:1137`):
    /// a living ACT_PASS/ACT_INIT monster not owned by the player, or another
    /// visible living player on the same map.
    pub(crate) fn is_companion_combat_target(
        &self,
        player: &PlayerState,
        map_id: &str,
        id: &str,
    ) -> bool {
        let Some(map) = self.maps.get(map_id) else {
            return false;
        };
        let player_target = self.online.values().any(|target| {
            target.name != player.name
                && target.location.map == map_id
                && !target.actor.dead
                && target.pools.life > 0
                && target.effects.timers[crate::effects::TIMER_HIDE] == 0
                && !crate::source_flags::active(target, crate::source_flags::HIDE)
                && player_entity_id(&target.name) == id
        });
        player_target
            || map.npcs.iter().any(|npc| {
                npc.id == id
                    && npc.is_alive()
                    && npc.state != EntityState::Dead
                    && npc.owner_name != player.name
                    && matches!(
                        npc.interaction,
                        EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack
                    )
            })
    }

    /// Plain left click: `GameMain.cpp:667` clears `m_Spc.m_Object`, then
    /// `GameMain.cpp:686` stores the clicked object. Only a valid combat object
    /// is retained, because the owned AI ignores every other kind. The world
    /// copy is updated immediately so the next owned-AI pass can adopt it.
    pub(crate) fn set_combat_object(
        &mut self,
        player: &mut PlayerState,
        map_id: &str,
        target_id: &str,
    ) -> bool {
        let selected = map_id == player.location.map
            && !player.actor.dead
            && player.pools.life > 0
            && !target_id.is_empty()
            && self.is_companion_combat_target(player, map_id, target_id);
        player.attack.combat_object = if selected {
            target_id.to_owned()
        } else {
            String::new()
        };
        if let Some(online) = self.online.get_mut(&player.name) {
            online
                .attack
                .combat_object
                .clone_from(&player.attack.combat_object);
        }
        selected
    }
}
