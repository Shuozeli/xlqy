//! Source auxiliary slots run without acquiring an enemy; attack slots do not.
use super::{
    percent, within_rect, Intent, Phase, PlayerObservation, Runtime, SkillObservation,
    TargetCapability, TargetObservation, TimerIndex,
};

impl Runtime {
    pub(super) fn select_skill<'a>(
        &mut self,
        support: bool,
        player: &PlayerObservation,
        target: Option<&TargetObservation>,
        targets: &[TargetObservation],
        skills: &'a [SkillObservation],
    ) -> Option<&'a SkillObservation> {
        if !support && target.is_none() {
            return None;
        }
        let config = self.config.as_ref()?;
        let slots = if support {
            &config.support_skills
        } else {
            &config.attack_skills
        };
        let timers = &mut self.slot_timers;
        slots.iter().enumerate().find_map(|(index, rule)| {
            let timer_index = TimerIndex::for_slot(support, index);
            if rule.disabled || !timers.ready(timer_index, rule.min_interval_ms) {
                return None;
            }
            // These explicit modern conditions still need a real enemy. Do not
            // invent one or reinterpret the actor's own life as enemy life.
            if rule.boss_only && target.is_none_or(|target| target.boss_kind == 0) {
                return None;
            }
            if rule.target_life_below_percent < 100
                && target.is_none_or(|target| {
                    percent(target.life, target.life_max) > rule.target_life_below_percent
                })
            {
                return None;
            }
            if percent(player.life, player.life_max) < rule.actor_life_above_percent
                || percent(player.mana, player.mana_max) < rule.actor_mana_above_percent
                || percent(player.thew, player.thew_max) < rule.actor_thew_above_percent
            {
                return None;
            }
            if !rule.require_buff_absent.is_empty()
                && player
                    .active_buffs
                    .iter()
                    .any(|buff| buff == &rule.require_buff_absent)
            {
                return None;
            }
            // Source consumes the slot before UseSkill, including rejected attempts.
            timers.consume(timer_index);
            let skill_id = player.quick_skill_ids.get(usize::from(rule.quick_slot?))?;
            if skill_id.is_empty() {
                return None;
            }
            skills
                .iter()
                .find(|skill| {
                    skill.skill_id == *skill_id
                        && skill.active_castable
                        && skill.ready
                        && skill.resources_available
                        // Remake guard: an auxiliary row casts at the actor
                        // (source AutoSkill UseSkill(GpSpc->m_X, m_Y)), so a
                        // skill that needs an enemy (捕捉, single-target
                        // attacks) would only be rejected or wasted there.
                        && !(support && skill.requires_enemy_target)
                })
                .filter(|skill| {
                    if rule.min_nearby_targets <= 1 {
                        return true;
                    }
                    // A self cast's area is centered on the actor, not on a selected
                    // enemy that the source AutoSkill does not require.
                    let (x, y) = if support {
                        (player.x, player.y)
                    } else {
                        target
                            .map(|target| (target.x, target.y))
                            .expect("attack target")
                    };
                    targets
                        .iter()
                        .filter(|nearby| {
                            nearby.capability == TargetCapability::Enemy
                                && nearby.life > 0
                                && within_rect(
                                    x,
                                    y,
                                    nearby.x,
                                    nearby.y,
                                    skill.aoe_range_x,
                                    skill.aoe_range_y,
                                )
                        })
                        .count()
                        >= usize::from(rule.min_nearby_targets)
                })
        })
    }

    pub(super) fn begin_skill(&mut self, skill: &SkillObservation, target_id: &str) -> Intent {
        self.next_action_id = self.next_action_id.saturating_add(1).max(1);
        self.pending_action_id = Some(self.next_action_id);
        self.phase = Phase::AwaitingAction;
        self.current_skill_id = skill.skill_id.clone();
        Intent::UseSkill {
            run_id: self.run_id,
            revision: self.revision,
            action_id: self.next_action_id,
            target_entity_id: target_id.to_owned(),
            skill_id: skill.skill_id.clone(),
        }
    }

    pub(super) fn begin_resource_counterattack_skill(
        &mut self,
        skill: &SkillObservation,
        target_id: &str,
    ) -> Intent {
        let intent = self.begin_skill(skill, target_id);
        self.resource_counterattack_action_id = self.pending_action_id;
        intent
    }
}
