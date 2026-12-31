//! A companion's fight with a monster, decided on every 40 ms frame.
//!
//! The original runs `KmNpc::ProcessAI` for TYPE_PET/TYPE_SMN on every client
//! frame: it strikes the moment it is within 80 x 40 of its target, also in
//! mid-run, at most once a second (`m_AttackTimer`), and sends out a new run
//! at most once a second (`m_AiTimer`). Deciding only once a second, as the
//! world did before, left a companion standing for up to a second after each
//! step of the fight; against monsters that live a few seconds it mostly
//! walked behind its owner.
//!
//! What differs from the original on purpose (the owner, 2026-12-25: a
//! companion is there to take the blows for its master):
//! - it stays on its monster while its owner walks away. The original called
//!   it back beyond 400 x 300; here that takes [`COMPANION_FIGHT_LEASH_X`] by
//!   [`COMPANION_FIGHT_LEASH_Y`].
//! - it gives a monster up that it could not strike for ten seconds, and goes
//!   home. The original stood there until its owner left.
//!
//! Work per frame: a few lookups by id for each player with a companion. All
//! monsters of the map are looked at only when a companion has lost its
//! target. Fights with other players stay with the one-second pass.
use super::{
    chase_npc_to_position, npc_view, MapInstance, OwnedSummonAttack, World,
    SOURCE_ENTITY_ACTION_RANGE_X, SOURCE_ENTITY_ACTION_RANGE_Y, SOURCE_OWNED_ATTACK_X,
    SOURCE_OWNED_ATTACK_Y, SOURCE_OWNED_FOLLOW_X, SOURCE_OWNED_FOLLOW_Y, SOURCE_OWNED_WARP_X,
    SOURCE_OWNED_WARP_Y,
};
use crate::passability::PassabilityMap;
use rand::Rng;
use xlqy3_shared::models::{
    EntityKind, EntityState, NpcInstance, NpcTargetKind, PlayerState, S2cMsg,
};

/// How far a fighting companion and its monster may be from the owner: three
/// times the distance at which an idle one is brought back, three times half
/// of the widest view. Walking there takes about ten seconds.
pub(crate) const COMPANION_FIGHT_LEASH_X: u16 = 3 * SOURCE_OWNED_WARP_X;
pub(crate) const COMPANION_FIGHT_LEASH_Y: u16 = 3 * SOURCE_OWNED_WARP_Y;

const STRIKE_EVERY_MS: u64 = 1_000;
/// The swing itself; the companion does nothing else meanwhile.
const SWING_MS: u64 = 600;
const CHASE_EVERY_MS: u64 = 1_000;
const GIVE_UP_AFTER_MS: u64 = 10_000;
/// How long a monster that was given up is left alone, unless the owner
/// points at it again.
const LEAVE_ALONE_MS: u64 = 5_000;

/// What a companion remembers of its fight.
#[derive(Debug, Clone, Default)]
pub(in crate::world) struct CompanionFight {
    /// The monster the times are about.
    target: String,
    /// Since when it has been after the target without a strike.
    chasing_since_ms: u64,
    next_run_ms: u64,
    rest_until_ms: u64,
    swing_until_ms: u64,
    /// The last frame that saw to this fight.
    frame_ms: Option<u64>,
    left_alone: String,
    left_alone_until_ms: u64,
}

impl CompanionFight {
    /// The frames look after the fight with `target`; the one-second pass has
    /// nothing to do for it.
    pub(in crate::world) fn seen_to(&self, target: &str, now_ms: u64) -> bool {
        self.target == target
            && self
                .frame_ms
                .is_some_and(|frame| now_ms.saturating_sub(frame) < CHASE_EVERY_MS)
    }

    pub(in crate::world) fn struck(&mut self, now_ms: u64) {
        self.rest_until_ms = now_ms.saturating_add(STRIKE_EVERY_MS);
        self.swing_until_ms = now_ms.saturating_add(SWING_MS);
    }

    pub(in crate::world) fn leaves_alone(&self, id: &str, now_ms: u64) -> bool {
        self.left_alone == id && now_ms < self.left_alone_until_ms
    }

    fn leave_alone(&mut self, id: &str, now_ms: u64) {
        self.left_alone = id.to_owned();
        self.left_alone_until_ms = now_ms.saturating_add(LEAVE_ALONE_MS);
    }
}

/// A living monster that fights the owner or one of his companions.
pub(in crate::world) struct Attacker<'a> {
    pub id: &'a str,
    pub x: u16,
    pub y: u16,
    /// Whom it strikes.
    pub strikes: NpcTargetKind,
}

fn within((ax, ay): (u16, u16), (bx, by): (u16, u16), x: u16, y: u16) -> bool {
    ax.abs_diff(bx) <= x && ay.abs_diff(by) <= y
}

fn near_owner(owner: (u16, u16), at: (u16, u16)) -> bool {
    within(owner, at, SOURCE_OWNED_FOLLOW_X, SOURCE_OWNED_FOLLOW_Y)
}

fn in_reach(companion: (u16, u16), target: (u16, u16)) -> bool {
    within(
        companion,
        target,
        SOURCE_OWNED_ATTACK_X,
        SOURCE_OWNED_ATTACK_Y,
    )
}

/// `KmNpc::ProcessAI` 自动反击: the first monster that attacks the owner, else
/// the first that attacks the companion itself. One far from its owner fights
/// on only against what stands beside it, and not while its owner needs it.
pub(in crate::world) fn next_attacker(
    attackers: &[Attacker<'_>],
    owner: (u16, u16),
    companion: &NpcInstance,
    fight: Option<&CompanionFight>,
    now_ms: u64,
) -> Option<String> {
    let at = (companion.x, companion.y);
    let own = match companion.entity_kind {
        EntityKind::Pet => NpcTargetKind::Pet,
        _ => NpcTargetKind::Summon,
    };
    let wanted = |attacker: &&Attacker<'_>| {
        !fight.is_some_and(|fight| fight.leaves_alone(attacker.id, now_ms))
    };
    let of_owner = attackers.iter().filter(wanted).find(|attacker| {
        attacker.strikes == NpcTargetKind::Player && near_owner(owner, (attacker.x, attacker.y))
    });
    let at_home = near_owner(owner, at);
    if of_owner.is_some() && !at_home {
        return None;
    }
    of_owner
        .or_else(|| {
            attackers.iter().filter(wanted).find(|attacker| {
                let there = (attacker.x, attacker.y);
                attacker.strikes == own
                    && (at_home && near_owner(owner, there)
                        || within(
                            at,
                            there,
                            SOURCE_ENTITY_ACTION_RANGE_X,
                            SOURCE_ENTITY_ACTION_RANGE_Y,
                        ))
            })
        })
        .map(|attacker| attacker.id.to_owned())
}

/// Whether a fight at `target` goes on although the owner has walked away.
pub(in crate::world) fn within_fight_leash(
    owner: (u16, u16),
    companion: (u16, u16),
    target: (u16, u16),
) -> bool {
    let near = |at| within(owner, at, COMPANION_FIGHT_LEASH_X, COMPANION_FIGHT_LEASH_Y);
    near(companion) && near(target)
}

fn is_living_monster(npc: &NpcInstance) -> bool {
    npc.entity_kind == EntityKind::Enemy && npc.is_alive() && npc.state != EntityState::Dead
}

/// Source owner-assist object (`KmNpc.cpp:1137`, `GpSpc->m_Object`): the
/// plain-click selection made before the owner arrives, otherwise the target
/// of the basic attack cycle the owner is already performing. A dead
/// selection counts as none (`KmNpc.cpp:1067`).
pub(in crate::world) fn source_combat_object<'a>(
    player: &'a PlayerState,
    map: Option<&MapInstance>,
) -> &'a str {
    let selected = player.combat_object.as_str();
    let dead = map
        .and_then(|map| map.find_npc(selected))
        .is_some_and(|npc| !npc.is_alive() || npc.state == EntityState::Dead);
    if selected.is_empty() || dead {
        &player.basic_attack_target
    } else {
        selected
    }
}

/// What the clients are told of a companion, when it changes.
type Shown = (u8, EntityState, String);

fn shown(npc: &NpcInstance) -> Shown {
    (npc.direction, npc.state, npc.owned_target_id.clone())
}

impl MapInstance {
    /// One 40 ms fight decision for the companions of `owner`, who is on this
    /// map. The strikes are settled by the caller.
    pub(in crate::world) fn drive_companions(
        &mut self,
        owner: &PlayerState,
        passability: &PassabilityMap,
        strikes: &mut Vec<OwnedSummonAttack>,
    ) {
        if owner.dead || owner.life <= 0 {
            return;
        }
        for index in self.companions_of(&owner.name) {
            let id = self.npcs[index].id.clone();
            let Some(follow) = self.owned_follow.get_mut(&id) else {
                continue;
            };
            let mut fight = std::mem::take(&mut follow.fight);
            let before = shown(&self.npcs[index]);
            self.drive_companion(index, owner, &mut fight, passability, strikes);
            if let Some(follow) = self.owned_follow.get_mut(&id) {
                follow.fight = fight;
            }
            if shown(&self.npcs[index]) != before {
                let npc = npc_view(&self.npcs[index]);
                self.broadcast(S2cMsg::NpcChanged { npc });
            }
        }
    }

    fn companions_of(&mut self, owner: &str) -> Vec<usize> {
        let pet = self.npc_index.find_pet_mut(&self.npcs, owner);
        let mut companions = self.npc_index.summon_indices_mut(&self.npcs, owner);
        companions.extend(pet);
        companions
    }

    fn drive_companion(
        &mut self,
        index: usize,
        owner: &PlayerState,
        fight: &mut CompanionFight,
        passability: &PassabilityMap,
        strikes: &mut Vec<OwnedSummonAttack>,
    ) {
        let now = self.motion_time_ms;
        let npc = &self.npcs[index];
        let swings = matches!(npc.state, EntityState::Attack | EntityState::Magic);
        if npc.hp <= 0 || npc.state == EntityState::Dead {
            return;
        }
        if swings && now < fight.swing_until_ms {
            if fight.target == npc.owned_target_id {
                fight.frame_ms = Some(now);
            }
            return;
        }
        let home = (owner.x, owner.y);
        let mut target = npc.owned_target_id.clone();
        if target.is_empty() {
            if self.obeys_an_order(&npc.id) {
                return;
            }
            target = self.owner_object(owner, npc, fight).unwrap_or_default();
        } else {
            match self.find_npc(&target) {
                Some(found) if is_living_monster(found) => (),
                // Another player or his summon.
                Some(found) if found.entity_kind != EntityKind::Enemy && found.is_alive() => return,
                None if target.starts_with("entity/player/") => return,
                _ => {
                    target = self
                        .owner_object(owner, npc, fight)
                        .or_else(|| self.scan_for_attacker(owner, npc, fight))
                        .unwrap_or_default();
                }
            }
        }
        let there = self.find_npc(&target).map(|npc| (npc.x, npc.y));
        let npc = &mut self.npcs[index];
        let here = (npc.x, npc.y);
        let Some(there) = there.filter(|&there| within_fight_leash(home, here, there)) else {
            // Nothing to do here: the follow pass brings it home.
            if swings || !npc.owned_target_id.is_empty() {
                npc.owned_target_id.clear();
                npc.state = EntityState::Stand;
            }
            fight.target.clear();
            return;
        };
        if fight.target != target {
            fight.chasing_since_ms = now;
            fight.next_run_ms = now;
            fight.target.clone_from(&target);
        }
        fight.frame_ms = Some(now);
        npc.owned_target_id = target;
        if in_reach(here, there) {
            fight.chasing_since_ms = now;
            if now >= fight.rest_until_ms {
                npc.direction = crate::movement::source_direction_from_vector(
                    i32::from(there.0) - i32::from(here.0),
                    i32::from(there.1) - i32::from(here.1),
                );
                npc.state = EntityState::Attack;
                fight.struck(now);
                strikes.push(OwnedSummonAttack {
                    owner_name: owner.name.clone(),
                    map_id: self.name.clone(),
                    summon_id: npc.id.clone(),
                    target_id: npc.owned_target_id.clone(),
                    target_kind: EntityKind::Enemy,
                    target_player: String::new(),
                });
            }
            return;
        }
        if now.saturating_sub(fight.chasing_since_ms) >= GIVE_UP_AFTER_MS {
            fight.target.clear();
            fight.leave_alone(&npc.owned_target_id, now);
            npc.owned_target_id.clear();
            npc.state = EntityState::Stand;
            return;
        }
        if now < fight.next_run_ms {
            return;
        }
        fight.next_run_ms = now.saturating_add(CHASE_EVERY_MS);
        if swings {
            npc.state = EntityState::Stand;
        }
        let mut rng = rand::thread_rng();
        let route = chase_npc_to_position(
            npc,
            &self.name,
            there.0,
            there.1,
            rng.gen_range(-64_i32..=64),
            rng.gen_range(-32_i32..=32),
            self.npc_routes.get_mut(&npc.id),
        );
        self.want_routes(route.into_iter().collect(), passability);
    }

    /// The owner's Shift order to go somewhere, not yet carried out.
    pub(in crate::world) fn obeys_an_order(&self, id: &str) -> bool {
        self.npc_routes
            .get(id)
            .is_some_and(super::npc_navigation::NpcMotion::is_manual)
            || self
                .owned_follow
                .get(id)
                .is_some_and(|follow| follow.awaits_order(self.motion_time_ms))
    }

    /// `KmNpc::ProcessAI` 帮主角打怪: what the owner attacks.
    fn owner_object(
        &self,
        owner: &PlayerState,
        companion: &NpcInstance,
        fight: &CompanionFight,
    ) -> Option<String> {
        let object = self.find_npc(source_combat_object(owner, Some(self)))?;
        let home = (owner.x, owner.y);
        (is_living_monster(object)
            && matches!(object.source_action, 1 | 2)
            && near_owner(home, (object.x, object.y))
            && near_owner(home, (companion.x, companion.y))
            && !fight.leaves_alone(&object.id, self.motion_time_ms))
        .then(|| object.id.clone())
    }

    fn scan_for_attacker(
        &self,
        owner: &PlayerState,
        companion: &NpcInstance,
        fight: &CompanionFight,
    ) -> Option<String> {
        let attackers: Vec<Attacker<'_>> = self
            .npcs
            .iter()
            .filter(|npc| npc.target_player == owner.name && is_living_monster(npc))
            .map(|npc| Attacker {
                id: &npc.id,
                x: npc.x,
                y: npc.y,
                strikes: npc.target_kind,
            })
            .collect();
        next_attacker(
            &attackers,
            (owner.x, owner.y),
            companion,
            Some(fight),
            self.motion_time_ms,
        )
    }

    /// `KmNpc::BeAttacked`/`BeMagiced` (KmNpc.cpp:1679-1686, 1755-1759): a
    /// monster has struck the owner or one of his companions, or turned on
    /// him. Every companion with nothing to do takes it on at once.
    pub(crate) fn companions_notice(&mut self, owner: &str, attacker: &str) {
        let Some(there) = self
            .find_npc(attacker)
            .filter(|npc| is_living_monster(npc))
            .map(|npc| (npc.x, npc.y))
        else {
            return;
        };
        for index in self.companions_of(owner) {
            let npc = &self.npcs[index];
            let here = (npc.x, npc.y);
            let left_alone = self
                .owned_follow
                .get(&npc.id)
                .is_some_and(|follow| follow.fight.leaves_alone(attacker, self.motion_time_ms));
            if npc.is_alive()
                && npc.state != EntityState::Dead
                && npc.owned_target_id.is_empty()
                && within(here, there, SOURCE_OWNED_WARP_X, SOURCE_OWNED_WARP_Y)
                && !left_alone
                && !self.obeys_an_order(&npc.id)
            {
                self.npcs[index].owned_target_id = attacker.to_owned();
            }
        }
    }

    /// The assistant wants `target` for itself, to catch it: the companions
    /// of `owner` let go of it. Returns how many did.
    pub(crate) fn companions_let_go(&mut self, owner: &str, target: &str) -> usize {
        let now = self.motion_time_ms;
        let mut changed = 0;
        for npc in &mut self.npcs {
            if npc.owner_name != owner
                || !matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
            {
                continue;
            }
            if npc.owned_target_id == target {
                npc.owned_target_id.clear();
                changed += 1;
            }
            if let Some(follow) = self.owned_follow.get_mut(&npc.id) {
                follow.fight.leave_alone(target, now);
            }
        }
        changed
    }
}

impl World {
    /// `KmNpc.cpp:1067`: the owner's selection ends with its target's death,
    /// so it does not come back to life with the next monster of that id.
    pub(in crate::world) fn forget_dead_combat_objects(&mut self) {
        for player in self.online.values_mut() {
            if player.combat_object.is_empty() {
                continue;
            }
            let map = self.maps.get(&player.map);
            if map
                .and_then(|map| map.find_npc(&player.combat_object))
                .is_some_and(|npc| !npc.is_alive() || npc.state == EntityState::Dead)
            {
                player.combat_object.clear();
            }
        }
    }
}
