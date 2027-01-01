//! Observe the same admitted decisions as the assistant. Never edit the profile
//! or invent a target when the normal search has nothing to fight.
use super::reminder::{Pace, Reminder};
use super::{
    combat_driver, protection, ActivityKind, Intent, Phase, PlayerObservation, Runtime,
    SkillObservation, TargetFilter, TargetObservation,
};
use crate::skills::CastShortage;

const PACE: Pace = Pace {
    after: 10_000,
    again: 300_000,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Blocker {
    NoGrades,
    EmptyNames,
    Filtered,
    Avoided,
    Escape,
    Rest,
    Chased,
    NoPath,
    Conditions,
    NoSkill,
    CompanionStalled,
    Short(CastShortage),
}

impl Blocker {
    fn message(self) -> &'static str {
        use Blocker::*;
        match self {
            NoGrades => xlqy3_shared::tr!("仙侣助手：未勾选任何怪物品质，不会打怪。请到「过滤助手」点「恢复全选」。"),
            EmptyNames => xlqy3_shared::tr!("仙侣助手：打怪名称名单为空，请填写完整怪名或关闭名称过滤。"),
            Filtered => xlqy3_shared::tr!("仙侣助手：附近的怪都被过滤了。请在「过滤助手」勾选对应品质，检查怪名是否完全一致。"),
            Avoided => xlqy3_shared::tr!("仙侣助手：逃跑设置排除了附近可打的怪。关闭总开关仍会跳过所选颜色，请取消勾选对应颜色。"),
            Escape => xlqy3_shared::tr!("仙侣助手：自动逃跑持续触发，已暂停打怪。请换个安全地点或调整逃跑颜色。"),
            Rest => xlqy3_shared::tr!("仙侣助手：自动打坐中，恢复后继续打怪。可补药或调整打坐阈值。"),
            Chased => xlqy3_shared::tr!("仙侣助手：自动打坐时被追击，正在躲避。请先补药或到安全处恢复。"),
            NoPath => xlqy3_shared::tr!("仙侣助手：多次寻路失败，暂时跳过附近的怪。请移到障碍物另一侧或更换挂机点。"),
            Conditions => xlqy3_shared::tr!("仙侣助手：攻击技能的使用条件未满足。请检查目标数量、首领限制和生命、体力、法力门槛。"),
            CompanionStalled => xlqy3_shared::tr!("仙侣助手：目标持续未受己方伤害。请检查宠物或召唤物的状态和距离，或启用角色攻击技能。"),
            NoSkill => xlqy3_shared::tr!("仙侣助手：没有可用攻击技能。请把已学的攻击技能放到快捷栏，并启用对应攻击栏。"),
            Short(CastShortage::Thew) => xlqy3_shared::tr!("仙侣助手：体力不足，无法释放攻击技能。请补充体力或换低消耗技能。"),
            Short(CastShortage::Mana) => xlqy3_shared::tr!("仙侣助手：法力不足，无法释放攻击技能。请补充法力或换低消耗技能。"),
            Short(CastShortage::Life) => xlqy3_shared::tr!("仙侣助手：生命不足，无法释放攻击技能。请先补血。"),
            Short(CastShortage::Dander) => xlqy3_shared::tr!("仙侣助手：怒气不足，请换用不消耗怒气的攻击技能。"),
            Short(CastShortage::Item) => xlqy3_shared::tr!("仙侣助手：缺少施法物品，请补齐物品或换用其他攻击技能。"),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct CombatNotice {
    timer: Reminder,
    reason: Option<Blocker>,
    last_ms: Option<u64>,
}

impl CombatNotice {
    pub(super) fn interrupt(&mut self) {
        self.reason = None;
        self.timer.take();
    }

    pub(super) fn observe(&mut self, run: u64, now: u64, reason: Option<Blocker>) {
        // A change of cause or a gap in the session restarts the ten seconds,
        // but all causes share the same five-minute throttle.
        if self.reason != reason || self.last_ms.is_some_and(|at| now.saturating_sub(at) > 2500) {
            self.timer.observe(run, now, false, PACE);
            self.timer.take();
        }
        self.reason = reason;
        self.last_ms = Some(now);
        self.timer.observe(run, now, reason.is_some(), PACE);
    }

    pub(super) fn take(&mut self) -> Option<String> {
        self.timer
            .take()
            .then_some(self.reason)
            .flatten()
            .map(|r| r.message().to_owned())
    }
}

impl Runtime {
    pub(super) fn observe_combat(
        &mut self,
        now: u64,
        player: &PlayerObservation,
        targets: &[TargetObservation],
        skills: &[SkillObservation],
        intents: &[Intent],
    ) {
        let reason = self.combat_blocker(player, targets, skills, intents);
        self.combat_notice.observe(self.run_id, now, reason);
    }

    fn combat_blocker(
        &self,
        player: &PlayerObservation,
        targets: &[TargetObservation],
        skills: &[SkillObservation],
        intents: &[Intent],
    ) -> Option<Blocker> {
        if matches!(
            self.phase,
            Phase::Idle | Phase::Suspended | Phase::Exchanging
        ) || player.dead
            || player.exclusive_activity
            || self.medicine_blocks_decision
            || player.casting_or_gathering
            || !player.basic_attack_target.is_empty()
            || intents
                .iter()
                .any(|i| matches!(i, Intent::UseSkill { .. } | Intent::BasicAttack { .. }))
        {
            return None;
        }
        let config = self.config.as_ref()?;
        let combat = config
            .activities
            .iter()
            .find(|a| a.enabled && a.kind == ActivityKind::Combat)?;
        match self.protection_state {
            protection::State::Escaping { .. } => return Some(Blocker::Escape),
            protection::State::Sitting => {
                return Some(if player.protection.meditation.chaser_within_800 {
                    Blocker::Chased
                } else {
                    Blocker::Rest
                })
            }
            protection::State::Normal => (),
        }
        let Some(lease) = &self.target else {
            return self.search_blocker(&combat.filter, targets);
        };
        if lease.activity != ActivityKind::Combat {
            return None;
        }
        let target = targets
            .iter()
            .find(|t| t.entity_id == lease.entity_id && t.supports(ActivityKind::Combat))?;
        if !combat_driver::in_attack_range(player, target)
            || !matches!(
                super::capture::plan(player, target, skills),
                super::capture::Plan::Fight
            )
        {
            return None;
        }
        if player.has_living_companions && config.attack_skills.iter().all(|row| row.disabled) {
            return Some(Blocker::CompanionStalled);
        }
        let mut reason = Blocker::NoSkill;
        for row in config.attack_skills.iter().filter(|r| !r.disabled) {
            let Some(id) = row
                .quick_slot
                .and_then(|k| player.quick_skill_ids.get(usize::from(k)))
            else {
                continue;
            };
            let Some(skill) = skills
                .iter()
                .find(|s| s.active_castable && s.skill_id == *id)
            else {
                continue;
            };
            if !row.conditions_met(player, Some(target))
                || !row.enough_targets(false, player, Some(target), targets, skill)
            {
                if reason == Blocker::NoSkill {
                    reason = Blocker::Conditions;
                }
                continue;
            }
            // A payable row may just be waiting on its cooldown or interval.
            let shortage = skill.shortage?;
            if !matches!(reason, Blocker::Short(_)) {
                reason = Blocker::Short(shortage);
            }
        }
        Some(reason)
    }

    fn search_blocker(
        &self,
        filter: &TargetFilter,
        targets: &[TargetObservation],
    ) -> Option<Blocker> {
        let mut reason = None;
        for target in targets.iter().filter(|t| t.supports(ActivityKind::Combat)) {
            if !target.source_attack_eligible && !target.blocked_by_escape {
                continue;
            }
            if !filter.matches(target) {
                reason.get_or_insert(Blocker::Filtered);
            } else if target.blocked_by_escape {
                if reason != Some(Blocker::NoPath) {
                    reason = Some(Blocker::Avoided);
                }
            } else if self.has_no_way_to(&target.entity_id) {
                reason = Some(Blocker::NoPath);
            } else {
                return None;
            }
        }
        if reason == Some(Blocker::Filtered) {
            if (1..=5).all(|g| filter.excluded_monster_grades.contains(&g)) {
                return Some(Blocker::NoGrades);
            }
            if filter.name_filter_enabled == Some(true)
                && filter
                    .include_exact_names
                    .iter()
                    .all(|n| n.trim().is_empty())
            {
                return Some(Blocker::EmptyNames);
            }
        }
        reason
    }
}
