use super::diagnostics::{Blocker, CombatNotice};
use super::*;

#[test]
fn only_filtered_monsters_for_ten_seconds_are_told_once() {
    // Arrange
    let mut notice = CombatNotice::default();
    let mut told = Vec::new();

    // Act
    for second in 0..60 {
        notice.observe(1, second * 1_000, Some(Blocker::Filtered));
        if notice.take().is_some() {
            told.push(second);
        }
    }

    // Assert
    assert_eq!(told, [10]);
}

#[test]
fn a_monster_to_fight_starts_the_wait_again() {
    // Arrange
    let mut notice = CombatNotice::default();
    notice.observe(1, 0, Some(Blocker::Filtered));
    notice.observe(1, 9_000, None);

    // Act
    notice.observe(1, 12_000, Some(Blocker::Filtered));

    // Assert
    assert!(notice.take().is_none());
}

#[test]
fn a_new_run_is_told_again() {
    // Arrange
    let mut notice = CombatNotice::default();
    for sec in 0..=10 {
        notice.observe(1, sec * 1000, Some(Blocker::Filtered));
    }
    assert!(notice.take().is_some());

    // Act
    for sec in 20..=30 {
        notice.observe(2, sec * 1000, Some(Blocker::Filtered));
    }

    // Assert
    assert!(notice.take().is_some());
}

fn observe(
    mut runtime: Runtime,
    actor: &PlayerObservation,
    targets: &[TargetObservation],
    skills: &[SkillObservation],
) -> Vec<String> {
    let mut lines = Vec::new();
    for second in 0..30 {
        let at = second * 1000;
        runtime.medicine_tick(
            at,
            &Default::default(),
            &Default::default(),
            &Default::default(),
        );
        runtime.main_loop_tick(at, actor, targets, skills);
        lines.extend(runtime.take_notices());
    }
    lines
}

fn combat() -> Runtime {
    running(config(vec![activity(ActivityKind::Combat)]))
}

#[test]
fn every_grade_subset_intersects_the_exact_name_gate() {
    for mask in 0..32 {
        for enabled in [false, true] {
            let filter = TargetFilter {
                excluded_monster_grades: (1..=5).filter(|g| mask & (1 << (g - 1)) == 0).collect(),
                name_filter_enabled: Some(enabled),
                include_exact_names: vec!["狼".into()],
                ..Default::default()
            };
            for grade in 1..=5 {
                for name in ["狼", "野狼"] {
                    let mut monster = target("wolf", name, TargetCapability::Enemy, 1010);
                    monster.monster_grade = grade;
                    let mut rule = activity(ActivityKind::Combat);
                    rule.filter = filter.clone();
                    let mut runtime = running(config(vec![rule]));
                    let intents = runtime.tick(1_000, &player(), &[monster], &[skill("fire", 100)]);
                    assert_eq!(
                        intents.iter().any(|i| matches!(i, Intent::UseSkill { target_entity_id, .. } if target_entity_id == "wolf")),
                        mask & (1 << (grade - 1)) != 0 && (!enabled || name == "狼"),
                        "mask={mask}, grade={grade}, name={name}, enabled={enabled}"
                    );
                }
            }
        }
    }
}

#[test]
fn nearby_monsters_distinguish_empty_grades_empty_names_and_escape_colors() {
    let mut wolf = target("wolf", "狼", TargetCapability::Enemy, 1200);
    let mut rule = activity(ActivityKind::Combat);
    rule.filter.name_filter_enabled = Some(false);
    rule.filter.excluded_monster_grades = (1..=5).collect();
    let lines = observe(
        running(config(vec![rule.clone()])),
        &player(),
        &[wolf.clone()],
        &[],
    );
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("恢复全选"));
    rule.filter.excluded_monster_grades.clear();
    rule.filter.name_filter_enabled = Some(true);
    rule.filter.include_exact_names = vec!["  ".into()];
    let lines = observe(running(config(vec![rule])), &player(), &[wolf.clone()], &[]);
    assert!(lines[0].contains("名单为空"));
    wolf.source_attack_eligible = false;
    assert!(observe(combat(), &player(), &[wolf.clone()], &[]).is_empty());
    wolf.blocked_by_escape = true;
    assert!(observe(combat(), &player(), &[wolf], &[])[0].contains("对应颜色"));
}

#[test]
fn resource_shortage_is_distinct_from_empty_slots_waiting_and_successful_fallback() {
    let mut fire = skill("fire", 300);
    fire.shortage = Some(crate::skills::CastShortage::Thew);
    let targets = [target("wolf", "狼", TargetCapability::Enemy, 1200)];
    let mut actor = player();
    let lines = observe(combat(), &actor, &targets, &[fire.clone()]);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("体力不足"));
    assert!(observe(combat(), &actor, &targets, &[])[0].contains("没有可用攻击技能"));
    fire.shortage = None;
    fire.ready = false;
    assert!(observe(combat(), &actor, &targets, &[fire]).is_empty());
    actor.basic_attack_target = "wolf".into();
    assert!(observe(combat(), &actor, &targets, &[]).is_empty());
}

#[test]
fn escape_is_seen_before_search_and_noncombat_runs_are_quiet() {
    let mut actor = player();
    actor.protection.escape_config.enabled = true;
    actor.protection.escape_config.green = true;
    actor.protection.escape.within_700[0] = true;
    actor.protection.escape.within_800[0] = true;
    let lines = observe(combat(), &actor, &[], &[]);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("自动逃跑"));
    for kind in [ActivityKind::Gather, ActivityKind::Pickup] {
        assert!(observe(running(config(vec![activity(kind)])), &actor, &[], &[]).is_empty());
    }
}

#[test]
fn conditions_and_meditation_have_distinct_remedies() {
    let targets = [target("wolf", "狼", TargetCapability::Enemy, 1200)];
    let mut cfg = config(vec![activity(ActivityKind::Combat)]);
    cfg.attack_skills[0].min_nearby_targets = 2;
    let fire = skill("fire", 300);
    let lines = observe(running(cfg), &player(), &targets, &[fire]);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("目标数量"));

    let mut actor = player();
    actor.protection.meditation_config = crate::db::source_assistant_config().meditation;
    actor.protection.meditation.thew.maximum = 100;
    actor.protection.meditation.thew.current = 5;
    for (chased, message) in [(false, "自动打坐中"), (true, "被追击")] {
        actor.protection.meditation.chaser_within_800 = chased;
        let lines = observe(combat(), &actor, &targets, &[]);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains(message));
    }
}

#[test]
fn repeated_route_refusal_is_not_an_empty_filter() {
    let mut runtime = combat();
    let targets = [target("wolf", "狼", TargetCapability::Enemy, 1500)];
    let actor = player();
    let mut lines = vec![];
    for second in 0..30 {
        let at = second * 1000;
        runtime.medicine_tick(
            at,
            &Default::default(),
            &Default::default(),
            &Default::default(),
        );
        for intent in runtime.main_loop_tick(at, &actor, &targets, &[skill("fire", 100)]) {
            if let Intent::NavigateToEntity { navigation_id, .. } = intent {
                runtime.remember_unreachable(&intent, (actor.x, actor.y), at);
                runtime.navigation_rejected(navigation_id);
            }
        }
        lines.extend(runtime.take_notices());
    }
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("寻路失败"));
}

#[test]
fn a_change_of_reason_restarts_the_wait_and_shares_the_throttle() {
    let mut notice = CombatNotice::default();
    let mut told = vec![];
    for sec in 0..=320 {
        let reason = match sec {
            0..=7 => Blocker::Filtered,
            8..=19 => Blocker::NoSkill,
            _ => Blocker::Avoided,
        };
        notice.observe(1, sec * 1000, Some(reason));
        if notice.take().is_some() {
            told.push(sec);
        }
    }
    assert_eq!(told, [18, 318]);
}

#[test]
fn a_living_companion_only_silences_diagnostics_when_the_fight_progresses() {
    let mut actor = player();
    actor.has_living_companions = true;
    let mut fire = skill("fire", 300);
    fire.shortage = Some(crate::skills::CastShortage::Thew);
    let mut targets = [target("wolf", "狼", TargetCapability::Enemy, 1200)];
    targets[0].life = 100;
    let lines = observe(combat(), &actor, &targets, &[fire]);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("体力不足"));
    assert!(observe(combat(), &actor, &targets, &[])[0].contains("没有可用攻击技能"));

    let mut cfg = config(vec![activity(ActivityKind::Combat)]);
    for row in &mut cfg.attack_skills {
        row.disabled = true;
    }
    let mut runtime = running(cfg);
    let mut notices = Vec::new();
    for second in 0..50 {
        // Our pet hits every five seconds, then only a stranger does.
        if second % 5 == 0 {
            targets[0].life -= 1;
            if second <= 25 {
                targets[0].team_damage += 1;
            }
        }
        let at = second * 1000;
        runtime.medicine_tick(
            at,
            &Default::default(),
            &Default::default(),
            &Default::default(),
        );
        runtime.main_loop_tick(at, &actor, &targets, &[]);
        for line in runtime.take_notices() {
            notices.push((second, line));
        }
    }
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].0, 35);
    assert!(notices[0].1.contains("检查宠物"));
}
