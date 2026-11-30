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
