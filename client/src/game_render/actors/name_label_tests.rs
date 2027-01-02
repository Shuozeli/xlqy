use super::*;
use crate::ui;

fn rgb8(color: Color) -> [u8; 4] {
    color.to_srgba().to_u8_array()
}

fn actor(kind: &str, name: &str) -> ui::Entity {
    ui::Entity {
        kind: kind.into(),
        name: name.into(),
        hp: 100,
        hp_max: 100,
        ..Default::default()
    }
}

#[test]
fn a_pet_name_names_its_owner_in_brackets() {
    // Arrange
    let pet = ui::Entity {
        owner_name: "张三".into(),
        ..actor("pet", "小白")
    };

    // Act
    let label = entity_label(&pet);

    // Assert
    assert_eq!(label.as_deref(), Some("小白[张三]"));
}

#[test]
fn a_summon_name_names_its_owner_in_brackets() {
    // Arrange
    let summon = ui::Entity {
        owner_name: "召唤者".into(),
        ..actor("summon", "冬灵霜华")
    };

    // Act
    let label = entity_label(&summon);

    // Assert
    assert_eq!(label.as_deref(), Some("冬灵霜华[召唤者]"));
}

#[test]
fn a_monster_with_the_same_name_as_a_pet_has_no_owner_suffix() {
    // Arrange
    let monster = actor("enemy", "小白");

    // Act
    let label = entity_label(&monster);

    // Assert
    assert_eq!(label.as_deref(), Some("小白"));
}

#[test]
fn an_owned_actor_without_a_known_owner_keeps_its_bare_name() {
    // Arrange
    let summon = actor("summon", "守卫");

    // Act
    let label = entity_label(&summon);

    // Assert
    assert_eq!(label.as_deref(), Some("守卫"));
}

#[test]
fn a_living_npc_with_an_element_shows_the_source_wu_xing_suffix() {
    for (wu_xing, expected) in [
        (0, "恶蛆"),
        (1, "恶蛆[金]"),
        (2, "恶蛆[木]"),
        (3, "恶蛆[水]"),
        (4, "恶蛆[火]"),
        (5, "恶蛆[土]"),
    ] {
        // Arrange
        let monster = ui::Entity {
            wu_xing,
            ..actor("enemy", "恶蛆")
        };

        // Act
        let label = entity_label(&monster);

        // Assert
        assert_eq!(label.as_deref(), Some(expected), "wu_xing {wu_xing}");
    }
}

#[test]
fn a_peelable_corpse_is_labelled_for_peeling() {
    // Arrange
    let corpse = ui::Entity {
        hp: 0,
        wu_xing: 4,
        ..actor("corpse", "野兔")
    };

    // Act
    let label = entity_label(&corpse);

    // Assert
    assert_eq!(label.as_deref(), Some("野兔[可剥取]"));
}

#[test]
fn an_unpeelable_corpse_draws_no_name() {
    // Arrange
    let corpse = ui::Entity {
        hp: 0,
        ..actor("corpse", "恶蛆")
    };

    // Act
    let label = entity_label(&corpse);

    // Assert
    assert_eq!(label, None);
}

#[test]
fn a_player_name_shows_the_source_pk_suffix() {
    for (pk, expected) in [(0, "李四"), (1, "李四[切磋]"), (2, "李四[仇杀]")] {
        // Arrange
        let player = ui::Entity {
            pk,
            ..actor("player", "李四")
        };

        // Act
        let label = entity_label(&player);

        // Assert
        assert_eq!(label.as_deref(), Some(expected), "pk {pk}");
    }
}

#[test]
fn talk_npcs_use_the_source_yellow_name() {
    // Arrange
    let talk = ui::Entity {
        interaction: EntityInteraction::Talk,
        ..actor("npc", "钱庄老板")
    };

    // Act
    let color = name_color(&talk);

    // Assert
    assert_eq!(rgb8(color), [255, 255, 0, 255]);
}

#[test]
fn monsters_pets_and_summons_share_the_source_class_palette() {
    for (grade, expected) in [
        (MonsterGrade::White, [255, 255, 255, 255]),
        (MonsterGrade::Green, [50, 255, 50, 255]),
        (MonsterGrade::Blue, [50, 200, 255, 255]),
        (MonsterGrade::Purple, [250, 100, 255, 255]),
        (MonsterGrade::Gold, [255, 200, 50, 255]),
    ] {
        for kind in ["enemy", "pet", "summon", "corpse"] {
            // Arrange
            let entity = ui::Entity {
                monster_grade: grade,
                boss_kind: ui::BossKind::Boss,
                ..actor(kind, "名")
            };

            // Act
            let color = name_color(&entity);

            // Assert
            assert_eq!(rgb8(color), expected, "{kind} {grade:?}");
        }
    }
}

#[test]
fn red_name_players_override_the_ascension_palette() {
    for (honor, expected) in [
        (2, [255, 255, 255, 255]),
        (3, [255, 128, 128, 255]),
        (10, [255, 64, 64, 255]),
        (20, [255, 0, 0, 255]),
    ] {
        // Arrange
        let player = ui::Entity {
            honor,
            ..actor("player", "王五")
        };

        // Act
        let color = name_color(&player);

        // Assert
        assert_eq!(rgb8(color), expected, "honor {honor}");
    }
}

#[test]
fn transmogged_pet_overhead_tag_distinguishes_default_renamed_hovered_and_plain() {
    let mut pet = ui::Entity {
        owner_name: "少侠".into(),
        pet_species: "齐天大圣".into(),
        transmog_skin: "冬之仙子".into(),
        ..actor("pet", "齐天大圣")
    };
    assert_eq!(entity_label(&pet).as_deref(), Some("齐天大圣[少侠]"));
    assert_eq!(pet_transmog_tag(&pet, false).as_deref(), Some("[幻·冬之仙子]"));
    assert_eq!(
        pet_transmog_tag(&pet, true).as_deref(),
        Some("[本体:齐天大圣 · 幻:冬之仙子]")
    );

    // Custom renamed pet always displays species + transmog
    pet.name = "小乖乖".into();
    assert_eq!(entity_label(&pet).as_deref(), Some("小乖乖[少侠]"));
    assert_eq!(
        pet_transmog_tag(&pet, false).as_deref(),
        Some("[本体:齐天大圣 · 幻:冬之仙子]")
    );

    // Non-transmogged pet has no second-line tag
    pet.transmog_skin.clear();
    assert_eq!(pet_transmog_tag(&pet, false), None);
    assert_eq!(pet_transmog_tag(&pet, true), None);
}
