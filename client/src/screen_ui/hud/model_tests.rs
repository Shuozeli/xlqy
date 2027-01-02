use super::*;

#[test]
fn mounted_status_follows_authoritative_state_and_death_has_priority() {
    // Arrange
    let mut world = ui::WorldSnapshot::default();
    world.char.mount = true;
    // Act
    let location = super::super::location::project(&world, &Default::default(), 0);
    let mounted = TopHudProjection::from_world(&world, &location, &Default::default());
    // Assert
    assert_eq!(mounted.state, "乘骑");
    world.char.dead = true;
    assert_eq!(
        TopHudProjection::from_world(&world, &location, &Default::default()).state,
        "死亡"
    );
    world.char.dead = false;
    world.char.mount = false;
    assert_eq!(
        TopHudProjection::from_world(&world, &location, &Default::default()).state,
        "正常"
    );
}

#[test]
fn resource_projection_clamps_and_preserves_labels() {
    let mut world = ui::WorldSnapshot::default();
    world.char.life = [75, 100];
    world.char.thew = [150, 100];
    world.char.mana = [-5, 80];
    let location = super::super::location::project(&world, &Default::default(), 0);
    let view = TopHudProjection::from_world(&world, &location, &Default::default());
    assert_eq!(
        (view.life.label.as_str(), view.life.fraction),
        ("75/100", 0.75)
    );
    assert_eq!(view.thew.fraction, 1.0);
    assert_eq!(
        (view.mana.label.as_str(), view.mana.fraction),
        ("0/80", 0.0)
    );
}

#[test]
fn quick_slots_keep_source_indices() {
    let mut world = ui::WorldSnapshot::default();
    world.char.level = 10;
    // Halfway through level 10: 9^4 + (10^4 - 9^4) / 2.
    world.char.exp = 6_561 + 1_720;
    world.quick_items.push(ui::ItemInstance {
        i: 3,
        name: "金创药".into(),
        icon: "item/potion".into(),
        qty: 12,
        ..Default::default()
    });
    world.quick_skill_ids[6] = "道家/剑术/007".into();
    let view = BottomHudProjection::from_world(&world);
    assert!(view.quick_items[0].is_none());
    assert_eq!(view.quick_items[3].as_ref().unwrap().quantity, 12);
    assert_eq!(
        view.quick_skills[6].as_ref().unwrap().skill_id,
        "道家/剑术/007"
    );
    assert_eq!(view.experience_label, "50.01%");
}

#[test]
fn quick_skill_projection_reads_remaining_and_level_interval() {
    // Arrange
    let mut world = ui::WorldSnapshot::default();
    world.quick_skill_ids[0] = "道家/炼气符".into();
    world.skills.push(xlqy_core::SkillEntry {
        skill_id: "道家/炼气符".into(),
        name: "炼气符".into(),
        level: 2,
        cooldown: 3,
        exp: 0,
    });
    std::sync::Arc::make_mut(&mut world.skill_defs).push(xlqy_core::SkillDef {
        skill_id: "道家/炼气符".into(),
        levels: vec![
            xlqy_core::SkillLevel {
                cooldown: 4,
                ..Default::default()
            },
            xlqy_core::SkillLevel {
                cooldown: 5,
                ..Default::default()
            },
        ],
        ..Default::default()
    });

    // Act
    let view = BottomHudProjection::from_world(&world);

    // Assert
    let skill = view.quick_skills[0].as_ref().expect("quick skill");
    assert_eq!((skill.cooldown_remaining, skill.cooldown_total), (3, 5));
}

#[test]
fn target_hud_projection_matches_source_draw_sel_npc_rules() {
    let mut world = ui::WorldSnapshot::default();
    world.entities.push(ui::Entity {
        id: "entity/enemy/1".into(),
        kind: "enemy".into(),
        name: "山贼".into(),
        level: 12,
        hp: 45,
        hp_max: 100,
        state: 1,
        ..Default::default()
    });
    world.entities.push(ui::Entity {
        id: "entity/enemy/dead".into(),
        kind: "enemy".into(),
        name: "倒下山贼".into(),
        level: 12,
        hp: 0,
        hp_max: 100,
        state: 8,
        ..Default::default()
    });
    world.entities.push(ui::Entity {
        id: "entity/npc/1".into(),
        kind: "npc".into(),
        name: "村长".into(),
        level: 1,
        hp: 100,
        hp_max: 100,
        state: 1,
        ..Default::default()
    });

    let location = super::super::location::project(&world, &Default::default(), 0);
    let live = TopHudProjection::from_world_with_target(
        &world,
        &location,
        &Default::default(),
        Some("entity/enemy/1"),
    );
    assert_eq!(
        live.target,
        Some(TargetHudProjection {
            label: "山贼[12级]".into(),
            fraction: 0.45,
            subline: None,
        })
    );
    let dead = TopHudProjection::from_world_with_target(
        &world,
        &location,
        &Default::default(),
        Some("entity/enemy/dead"),
    );
    assert_eq!(dead.target, None);
    let npc = TopHudProjection::from_world_with_target(
        &world,
        &location,
        &Default::default(),
        Some("entity/npc/1"),
    );
    assert_eq!(npc.target, None);

    // Stealthed target hides DrawSelNpc until EFFECT_FIND_HIDE is active.
    world.entities.push(ui::Entity {
        id: "entity/player/刺客".into(),
        kind: "player".into(),
        name: "刺客".into(),
        level: 30,
        hp: 80,
        hp_max: 100,
        state: 1,
        hidden: true,
        ..Default::default()
    });
    let hidden = TopHudProjection::from_world_with_target(
        &world,
        &location,
        &Default::default(),
        Some("entity/player/刺客"),
    );
    assert_eq!(hidden.target, None);

    world.control.find_hide_seconds = 6;
    let revealed = TopHudProjection::from_world_with_target(
        &world,
        &location,
        &Default::default(),
        Some("entity/player/刺客"),
    );
    assert_eq!(
        revealed.target,
        Some(TargetHudProjection {
            label: "刺客[30级]".into(),
            fraction: 0.8,
            subline: None,
        })
    );
}

#[test]
fn target_hud_shows_dual_identity_subline_for_transmogged_pets() {
    let mut world = ui::WorldSnapshot::default();
    world.entities.push(ui::Entity {
        id: "entity/pet/other".into(),
        kind: "pet".into(),
        name: "小乖乖".into(),
        owner_name: "路人甲".into(),
        pet_species: "齐天大圣".into(),
        transmog_skin: "冬之仙子".into(),
        level: 95,
        hp: 800,
        hp_max: 1000,
        state: 1,
        ..Default::default()
    });
    world.entities.push(ui::Entity {
        id: "entity/pet/plain".into(),
        kind: "pet".into(),
        name: "雪刃虎".into(),
        owner_name: "路人乙".into(),
        pet_species: "雪刃虎".into(),
        transmog_skin: String::new(),
        level: 60,
        hp: 500,
        hp_max: 500,
        state: 1,
        ..Default::default()
    });
    let location = super::super::location::project(&world, &Default::default(), 0);

    let transmogged = TopHudProjection::from_world_with_target(
        &world,
        &location,
        &Default::default(),
        Some("entity/pet/other"),
    );
    assert_eq!(
        transmogged.target,
        Some(TargetHudProjection {
            label: "小乖乖[95级]".into(),
            fraction: 0.8,
            subline: Some("本体：齐天大圣 · 幻化：冬之仙子".into()),
        })
    );

    let plain = TopHudProjection::from_world_with_target(
        &world,
        &location,
        &Default::default(),
        Some("entity/pet/plain"),
    );
    assert_eq!(plain.target.and_then(|t| t.subline), None);
}
