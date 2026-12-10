//! Player skills against players: source `SpcPkMpc` and `DelSpcHurt`.
//!
//! The selected client never reports a player's skill damage on another
//! player (blade2 KmNpc.cpp:1768-1771「玩家PK伤害服务器计算」). Instead
//! `RecvSpcMagic` calls `SpcPkMpc` for every ATTACK/LOWER cast
//! (GameServer GameMain.cpp:1968-1972), which queues a delayed `KmHurt` on
//! each player within 400×300 that `IsCanPk` allows, using a per-movement
//! geometry (GameMain.cpp:20685-20800). `DelSpcHurt` resolves each entry on
//! the victim's one-second timer (GameMain.cpp:19221-19305): the victim must
//! still be inside the skill range of the point where it stood when the hurt
//! was queued, then `SpcBeAttackByMpc` applies the damage.
//!
//! The world tick resolves the geometry and the damage roll; the victim's
//! authenticated session re-runs the `can_damage` gate and owns the damage,
//! death and punishment transaction (`session::advance_pvp_hit`).

use rand::Rng;
use xlqy3_shared::models::ActionKind;

use super::{CombatSessionEvent, PvpHit, PvpHitSource, World};

/// A released ATTACK/LOWER player skill, published after the caster's cast
/// transaction commits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PvpSkillCast {
    pub caster_name: String,
    pub map_id: String,
    pub skill_id: String,
    pub caster_x: u16,
    pub caster_y: u16,
    /// Source `m_DestX/m_DestY`.
    pub dest_x: u16,
    pub dest_y: u16,
    /// Source `m_SpcName`: the locked player target, empty otherwise.
    pub target_player: String,
}

/// Source `KmHurt` for a player-cast skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPvpHurt {
    pub remaining_ticks: u8,
    pub victim: String,
    pub attacker: String,
    pub map_id: String,
    pub skill_id: String,
    /// Source `Hurt->m_X/m_Y`: the victim's position when queued.
    pub origin_x: u16,
    pub origin_y: u16,
}

/// The `(delay, count)` hurts `SpcPkMpc` queues for one candidate, by the
/// skill's `m_MoveType`, given the caster/candidate offset.
pub(crate) fn source_pk_hurts(
    move_code: i32,
    range: i32,
    dx: u32,
    dy: u32,
    dest_dx: u32,
    dest_dy: u32,
    locked_on_candidate: bool,
) -> Vec<u8> {
    let range = u32::try_from(range.max(0)).unwrap_or(0);
    let within = |x: u32, y: u32| dx <= x && dy <= y;
    let at_destination = dest_dx <= range && dest_dy <= range / 2;
    let mut hurts = Vec::new();
    match move_code {
        // 单个飞行 / 平行飞行
        1 | 2 => {
            if within(256, 128) {
                hurts.push(1);
            }
        }
        // 扇形飞行 / 多个飞行
        3 | 5 => {
            if within(128, 64) {
                hurts.push(1);
            }
            if within(256, 128) {
                hurts.push(2);
            }
        }
        // 环形飞行
        4 => {
            if within(64, 32) {
                hurts.extend([1, 1]);
            }
            if within(128, 64) {
                hurts.extend([2, 2]);
            }
            if within(256, 128) {
                hurts.extend([3, 3]);
            }
        }
        // 多个跟踪
        11 => {
            if locked_on_candidate {
                hurts.extend([1, 2, 3]);
            }
        }
        // 单个跟踪, 锁定法术, 近身范围锁定
        10 | 12..=15 | 30 => {
            if locked_on_candidate {
                hurts.push(2);
            }
        }
        // 自身范围
        17 => {
            if dx <= range && dy <= range / 2 {
                hurts.push(2);
            }
        }
        // 范围定点
        16 => {
            if at_destination {
                hurts.push(2);
            }
        }
        18..=26 | 28 | 29 => {
            if at_destination {
                hurts.extend([2, 3]);
            }
        }
        // 火墙
        27 => {
            if at_destination {
                hurts.extend([2, 3, 4, 5]);
            }
        }
        _ => {}
    }
    hurts
}

impl World {
    /// Source `SpcPkMpc(Spc, Map, Skill)`.
    pub(crate) fn queue_spc_pk_mpc(&mut self, cast: &PvpSkillCast) {
        let Some(caster) = self
            .online
            .get(&cast.caster_name)
            .filter(|caster| caster.location.map == cast.map_id)
        else {
            return;
        };
        let Some(map) = self.maps.get(&cast.map_id) else {
            return;
        };
        // 城镇地图只能切磋
        if map.pk_mode == 0 && caster.standing.pk == crate::social::PK_MODE_PEACE {
            return;
        }
        let Some(template) = self.data.skills.get_by_id(&cast.skill_id) else {
            return;
        };
        let mut queued = Vec::new();
        for candidate in self.online.values().filter(|candidate| {
            candidate.location.map == cast.map_id && candidate.name != caster.name
        }) {
            let dx = u32::from(cast.caster_x.abs_diff(candidate.location.x));
            let dy = u32::from(cast.caster_y.abs_diff(candidate.location.y));
            if dx > 400 || dy > 300 {
                continue;
            }
            // The source passes the caster in the victim slot here; the
            // resolving `SpcBeAttackByMpc` checks again with the real roles.
            let same_party = self.players_share_party(&caster.name, &candidate.name);
            if !crate::social::can_pk(
                caster,
                candidate,
                map.pk_mode,
                &self.data.pk_rules,
                same_party,
            ) {
                continue;
            }
            let hurts = source_pk_hurts(
                template.move_code,
                template.attack_range,
                dx,
                dy,
                u32::from(cast.dest_x.abs_diff(candidate.location.x)),
                u32::from(cast.dest_y.abs_diff(candidate.location.y)),
                cast.target_player == candidate.name,
            );
            queued.extend(hurts.into_iter().map(|ticks| PendingPvpHurt {
                remaining_ticks: ticks,
                victim: candidate.name.clone(),
                attacker: caster.name.clone(),
                map_id: cast.map_id.clone(),
                skill_id: cast.skill_id.clone(),
                origin_x: candidate.location.x,
                origin_y: candidate.location.y,
            }));
        }
        self.pending_pvp_hurts.extend(queued);
    }

    /// One source `DelSpcHurt` pass over every queued player-skill hurt.
    pub(crate) fn resolve_due_pvp_hurts(&mut self, rng: &mut impl Rng) {
        let mut due = Vec::new();
        self.pending_pvp_hurts.retain_mut(|pending| {
            pending.remaining_ticks = pending.remaining_ticks.saturating_sub(1);
            if pending.remaining_ticks == 0 {
                due.push(pending.clone());
                false
            } else {
                true
            }
        });
        for pending in due {
            if let Some(hit) = self.resolve_pvp_hurt(&pending, rng) {
                self.mailboxes
                    .combat
                    .post(&pending.victim, CombatSessionEvent::PlayerHit(hit));
            }
        }
    }

    fn resolve_pvp_hurt(&self, pending: &PendingPvpHurt, rng: &mut impl Rng) -> Option<PvpHit> {
        let victim = self
            .online
            .get(&pending.victim)
            .filter(|victim| victim.location.map == pending.map_id)?;
        let attacker = self
            .online
            .get(&pending.attacker)
            .filter(|attacker| attacker.location.map == pending.map_id)?;
        let template = self.data.skills.get_by_id(&pending.skill_id)?;
        let entry = attacker
            .skills
            .iter()
            .find(|entry| entry.skill_id == pending.skill_id)?;
        let mut level = crate::skills::runtime_level_for_entry(template, entry)?;
        let range = u16::try_from(template.attack_range.max(0)).unwrap_or(u16::MAX);
        if pending.origin_x.abs_diff(victim.location.x) > range
            || pending.origin_y.abs_diff(victim.location.y) > range / 2
        {
            return None;
        }
        if !matches!(template.func.as_str(), "3" | "6") {
            return None;
        }
        if template.appendable == 1 {
            crate::combat::apply_append_effects(attacker, &mut level);
        }
        let hit = crate::combat::resolve_player_skill_player_hit(
            attacker,
            victim,
            template,
            &level,
            &self.data.skills,
            rng,
        );
        Some(PvpHit {
            target_player: victim.name.clone(),
            attacker_name: attacker.name.clone(),
            attacker_entity_id: super::player_entity_id(&attacker.name),
            map_id: pending.map_id.clone(),
            action_kind: ActionKind::Skill,
            ability: entry.name.clone(),
            attacker_x: attacker.location.x,
            attacker_y: attacker.location.y,
            direction: crate::movement::source_direction_from_vector(
                i32::from(victim.location.x) - i32::from(attacker.location.x),
                i32::from(victim.location.y) - i32::from(attacker.location.y),
            ),
            damage: hit.damage,
            shield_remaining: hit.shield_remaining,
            critical: hit.is_crit,
            is_miss: hit.is_miss,
            element: hit.element,
            source: PvpHitSource::Skill {
                skill_id: template.id.clone(),
                level: Box::new(level),
                learned_level: entry.level,
            },
        })
    }

    /// Drop queued player-skill hurts that name a renamed or removed player.
    pub(crate) fn forget_pvp_hurts_of(&mut self, name: &str) {
        self.pending_pvp_hurts
            .retain(|pending| pending.victim != name && pending.attacker != name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_flight_reaches_within_256_by_128_after_one_tick() {
        // Arrange
        let (dx, dy) = (256, 128);

        // Act
        let hurts = source_pk_hurts(1, 0, dx, dy, 999, 999, false);

        // Assert
        assert_eq!(hurts, [1]);
    }

    #[test]
    fn ring_flight_queues_paired_hurts_per_ring() {
        // Arrange
        let (dx, dy) = (60, 30);

        // Act
        let hurts = source_pk_hurts(4, 0, dx, dy, 999, 999, false);

        // Assert
        assert_eq!(hurts, [1, 1, 2, 2, 3, 3]);
    }

    #[test]
    fn locked_magic_hurts_only_the_locked_player() {
        // Arrange
        let (dx, dy) = (10, 10);

        // Act
        let locked = source_pk_hurts(12, 64, dx, dy, 0, 0, true);
        let bystander = source_pk_hurts(12, 64, dx, dy, 0, 0, false);

        // Assert
        assert_eq!((locked, bystander), (vec![2], Vec::new()));
    }

    #[test]
    fn fire_wall_queues_four_hurts_inside_the_destination_range() {
        // Arrange
        let range = 100;

        // Act
        let inside = source_pk_hurts(27, range, 300, 200, 100, 50, false);
        let outside = source_pk_hurts(27, range, 300, 200, 101, 50, false);

        // Assert
        assert_eq!((inside, outside), (vec![2, 3, 4, 5], Vec::new()));
    }
}
