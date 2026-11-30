use super::bound_visuals;
use xlqy_core::*;

fn fixture() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.quick_skill_ids[1] = "source-summon".into();
    world.skills.push(SkillEntry {
        skill_id: "source-summon".into(),
        level: 2,
        ..Default::default()
    });
    std::sync::Arc::make_mut(&mut world.skill_defs).push(SkillDef {
        skill_id: "source-summon".into(),
        automation: SkillAutomation {
            activation: SkillActivation::Active,
            function: SkillFunction::Summon,
            ..Default::default()
        },
        levels: ["/char/召唤/001.chr", "\\Char\\召唤\\003.CHR"]
            .into_iter()
            .map(|chr| SkillLevel {
                summon_chr: chr.into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    });
    std::sync::Arc::make_mut(&mut world.entity_visuals).insert(
        entity_visual_key("summon", "/char/召唤/003.chr"),
        Sprite {
            frame_base: "source-bound-sheet".into(),
            ..Default::default()
        },
    );
    world
}

#[test]
fn learned_level_resolves_registry_before_any_summon_exists() {
    // Arrange
    let world = fixture();
    // Act
    let visuals = bound_visuals(&world);
    // Assert
    assert_eq!(visuals.len(), 1);
    assert_eq!(visuals[0].frame_base, "source-bound-sheet");
    assert!(world.entities.is_empty());
}

#[test]
fn repeated_bindings_share_one_visual_and_unbinding_releases_it() {
    // Arrange
    let mut world = fixture();
    world.quick_skill_ids[3] = world.quick_skill_ids[1].clone();
    assert_eq!(bound_visuals(&world).len(), 1);
    world.quick_skill_ids = Default::default();
    // Act
    let visuals = bound_visuals(&world);
    // Assert
    assert!(visuals.is_empty());
}

#[test]
fn missing_unlearned_passive_or_wrong_identity_never_guesses_a_sheet() {
    for fault in 0..7 {
        // Arrange
        let mut world = fixture();
        match fault {
            0 => world.skills[0].level = 0,
            1 => world.skills[0].level = 3,
            2 => std::sync::Arc::make_mut(&mut world.skill_defs)[0].automation.function = SkillFunction::Attack,
            3 => std::sync::Arc::make_mut(&mut world.skill_defs)[0].automation.activation = SkillActivation::Passive,
            4 => std::sync::Arc::make_mut(&mut world.skill_defs)[0].levels[1].summon_chr.clear(),
            5 => std::sync::Arc::make_mut(&mut world.skill_defs)[0].levels[1].summon_chr = "/char/召唤/004.chr".into(),
            _ => std::sync::Arc::make_mut(&mut world.entity_visuals).clear(),
        }
        // Act
        let visuals = bound_visuals(&world);
        // Assert
        assert!(visuals.is_empty(), "fault {fault}");
    }
}
