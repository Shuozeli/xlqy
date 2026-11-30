use xlqy_core::{
    build_view, reduce, SkillDef, SkillEntry, SkillState, UiEvent, UiModel, WindowId, WorldSnapshot,
};

#[test]
fn production_uppercase_life_functions_use_life_points_and_only_live_stays_in_the_window() {
    // KmMySkill::OnMouseDown (Skill.cpp:140-143): FUNC_LIVE cannot be picked
    // up; FUNC_CATCH (捕捉宠物) upgrades with life points but goes to F1-F10.
    for (function, expected) in [("LIVE", SkillState::Life), ("CATCH", SkillState::Usable)] {
        // Arrange
        let mut world = WorldSnapshot::default();
        std::sync::Arc::make_mut(&mut world.skill_defs).push(SkillDef {
            skill_id: "生活/挖矿".into(),
            name: "采矿".into(),
            func: function.into(),
            page: 3,
            max_level: 10,
            ..Default::default()
        });
        world.skills.push(SkillEntry {
            skill_id: "生活/挖矿".into(),
            level: 1,
            ..Default::default()
        });
        let mut model = UiModel::default();
        reduce(&mut model, UiEvent::OpenWindow(WindowId::Skill));
        reduce(&mut model, UiEvent::SkillPage(3));
        // Act
        let panel = build_view(&model, &world).skill.unwrap();
        // Assert
        assert!(panel.skills[0].is_life);
        assert_eq!(panel.skills[0].state, expected, "{function}");
        assert!(panel.learned[0].is_life);
        assert!(!panel.skills[0].can_advance, "no points or proficiency");
    }
}

#[test]
fn source_proficiency_boundaries_and_points_control_life_advancement() {
    for (function, name, level, needed) in [
        ("LIVE", "采矿", 1, 400),
        ("LIVE", "摘取", 1, 400),
        ("LIVE", "剥取", 1, 400),
        ("LIVE", "制药", 1, 200),
        ("CATCH", "捕捉宠物", 1, 50),
    ] {
        for (exp, points, allowed) in [
            (needed - 1, 1, false),
            (needed, 0, false),
            (needed, 1, true),
        ] {
            // Arrange
            let mut world = WorldSnapshot::default();
            world.char.live_pts = points;
            std::sync::Arc::make_mut(&mut world.skill_defs).push(SkillDef {
                skill_id: "生活/test".into(),
                name: name.into(),
                func: function.into(),
                page: 3,
                max_level: 10,
                ..Default::default()
            });
            world.skills.push(SkillEntry {
                skill_id: "生活/test".into(),
                level,
                exp,
                ..Default::default()
            });
            let mut model = UiModel::default();
            reduce(&mut model, UiEvent::OpenWindow(WindowId::Skill));
            reduce(&mut model, UiEvent::SkillPage(3));
            // Act
            let panel = build_view(&model, &world).skill.unwrap();
            // Assert
            assert_eq!(panel.skills[0].proficiency, exp);
            assert_eq!(panel.skills[0].required_proficiency, Some(needed));
            assert_eq!(panel.skills[0].can_advance, allowed);
        }
    }
}
