use super::*;

#[test]
fn production_callback_applies_each_source_allowlist_before_choosing_a_target() {
    for (kind, capability) in [
        (ActivityKind::Pickup, TargetCapability::PickupItem),
        (ActivityKind::Combat, TargetCapability::Enemy),
        (ActivityKind::Gather, TargetCapability::GatherNode),
        (ActivityKind::Mine, TargetCapability::MineNode),
    ] {
        for (enabled, lines, expected) in [
            (true, vec!["允许".into()], Some("allowed")),
            (true, vec![], None),
            (true, vec!["".into()], None),
            (false, vec!["允许".into()], Some("denied")),
        ] {
            // Arrange: nearer nonmatching target must not mask farther match.
            let mut activity = activity(kind);
            activity.filter.name_filter_enabled = Some(enabled);
            activity.filter.include_exact_names = lines;
            let mut runtime = running(config(vec![activity]));
            let targets = [
                target("denied", "允许前缀", capability, 1_005),
                target("allowed", "允许", capability, 1_010),
            ];
            runtime.medicine_tick(
                0,
                &Default::default(),
                &Default::default(),
                &Default::default(),
            );
            runtime.main_loop_tick(0, &player(), &[], &[]);
            runtime.medicine_tick(
                1_000,
                &Default::default(),
                &Default::default(),
                &Default::default(),
            );
            // Act: real admitted callback, not the test-only synthetic tick clock.
            let intents = runtime.main_loop_tick(1_000, &player(), &targets, &[skill("fire", 100)]);
            // Assert
            let selected = intents.iter().find_map(|intent| match intent {
                Intent::UseSkill {
                    target_entity_id, ..
                }
                | Intent::ResourceAction {
                    target_entity_id, ..
                } => Some(target_entity_id.as_str()),
                Intent::PickupItem { drop_id, .. } => Some(drop_id.as_str()),
                _ => None,
            });
            assert_eq!(
                selected, expected,
                "{kind:?} enabled={enabled}: {intents:?}"
            );
        }
    }
}

/// The assistant's own callback, with the medicine step a session runs first.
fn callback(runtime: &mut Runtime, second: u64, targets: &[TargetObservation]) -> Option<String> {
    let at = second * 1_000;
    runtime.medicine_tick(at, &Default::default(), &Default::default(), &Default::default());
    runtime.main_loop_tick(at, &player(), targets, &[skill("fire", 100)]);
    runtime.take_notices().pop()
}

fn running_with_list(names: &[&str]) -> Runtime {
    let mut combat = activity(ActivityKind::Combat);
    combat.filter.name_filter_enabled = Some(true);
    combat.filter.include_exact_names = names.iter().map(|name| (*name).to_owned()).collect();
    running(config(vec![combat]))
}

#[test]
fn a_run_whose_filter_hides_every_monster_tells_the_player() {
    // Arrange
    let mut runtime = running_with_list(&["没有这种怪"]);
    let targets = [target("wolf", "狼", TargetCapability::Enemy, 1_010)];

    // Act
    let told = (0..30).filter_map(|second| callback(&mut runtime, second, &targets)).count();

    // Assert
    assert_eq!(told, 1);
}

#[test]
fn a_run_with_no_monster_near_says_nothing() {
    // Arrange
    let mut runtime = running_with_list(&["没有这种怪"]);

    // Act
    let told = (0..30).filter_map(|second| callback(&mut runtime, second, &[])).count();

    // Assert
    assert_eq!(told, 0);
}
