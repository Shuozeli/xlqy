use super::*;
use crate::{Entity, SkillAutomation, SkillDef, SkillFunction, SkillTarget, WorldSnapshot};

pub(super) fn world_with(
    skill_id: &str,
    function: SkillFunction,
    target: SkillTarget,
) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.x = 1000;
    world.char.y = 2000;
    std::sync::Arc::make_mut(&mut world.skill_defs).push(SkillDef {
        skill_id: skill_id.into(),
        automation: SkillAutomation {
            function,
            target,
            ..Default::default()
        },
        ..Default::default()
    });
    world
}

pub(super) fn actor(id: &str, kind: &str) -> Entity {
    Entity {
        id: id.into(),
        kind: kind.into(),
        x: 50,
        y: 60,
        ..Default::default()
    }
}

#[test]
fn heal_aimed_at_a_monster_lands_on_the_caster() {
    // Arrange
    let world = world_with("道家/炼气符", SkillFunction::Recover, SkillTarget::Entity);
    let monster = actor("entity/npc/1", "enemy");

    // Act
    let aim = source_skill_aim(&world, "道家/炼气符", Some(&monster), (5, 6));

    // Assert
    assert_eq!(
        aim,
        SkillAim {
            target_id: String::new(),
            x: 1000,
            y: 2000
        }
    );
}

#[test]
fn area_heal_with_nothing_aimed_lands_on_the_caster_not_the_clicked_point() {
    // Arrange: 炼气符 is func 2 / POINT_OR_AREA in data/skills.
    let world = world_with(
        "道家/炼气符",
        SkillFunction::Recover,
        SkillTarget::PointOrArea,
    );

    // Act
    let aim = source_skill_aim(&world, "道家/炼气符", None, (5, 6));

    // Assert
    assert_eq!(
        aim,
        SkillAim {
            target_id: String::new(),
            x: 1000,
            y: 2000
        }
    );
}

#[test]
fn heal_aimed_at_another_player_keeps_that_player() {
    // Arrange
    let world = world_with("道家/炼气符", SkillFunction::Recover, SkillTarget::Entity);
    let friend = actor("entity/player/朋友", "player");

    // Act
    let aim = source_skill_aim(&world, "道家/炼气符", Some(&friend), (5, 6));

    // Assert
    assert_eq!(aim.target_id, "entity/player/朋友");
}

#[test]
fn attack_keeps_a_talk_npc_or_player_target_like_the_source_client() {
    // Arrange: KmSpc::UseSkill (blade2/src/KmSpc.cpp:287-338) keeps an NPC or
    // player m_Npc for FUNC_ATTACK and casts; the server applies no damage.
    let world = world_with("释家/武道/001", SkillFunction::Attack, SkillTarget::Entity);
    let npc = actor("entity/npc/vendor", "npc");
    let player = actor("entity/player/朋友", "player");

    // Act
    let aims = [
        source_skill_aim(&world, "释家/武道/001", Some(&npc), (5, 6)),
        source_skill_aim(&world, "释家/武道/001", Some(&player), (5, 6)),
    ];

    // Assert
    assert_eq!(aims[0].target_id, "entity/npc/vendor");
    assert_eq!(aims[1].target_id, "entity/player/朋友");
    assert_eq!((aims[0].x, aims[0].y), (50, 60));
}

#[test]
fn attack_keeps_the_monster_target() {
    // Arrange
    let world = world_with("道家/火符", SkillFunction::Attack, SkillTarget::Entity);
    let monster = actor("entity/npc/1", "enemy");

    // Act
    let aim = source_skill_aim(&world, "道家/火符", Some(&monster), (5, 6));

    // Assert
    assert_eq!(
        aim,
        SkillAim {
            target_id: "entity/npc/1".into(),
            x: 50,
            y: 60
        }
    );
}

#[test]
fn self_only_skill_never_carries_a_target() {
    // Arrange
    let world = world_with(
        "道家/护身",
        SkillFunction::Enhance,
        SkillTarget::SelfOrCasterArea,
    );
    let friend = actor("entity/player/朋友", "player");

    // Act
    let aim = source_skill_aim(&world, "道家/护身", Some(&friend), (5, 6));

    // Assert
    assert_eq!(
        aim,
        SkillAim {
            target_id: String::new(),
            x: 1000,
            y: 2000
        }
    );
}

#[test]
fn resource_nodes_are_never_skill_targets() {
    // Arrange
    let world = world_with("道家/火符", SkillFunction::Attack, SkillTarget::PointOrArea);
    let ore = actor("entity/npc/ore", "dig");

    // Act
    let aim = source_skill_aim(&world, "道家/火符", Some(&ore), (5, 6));

    // Assert
    assert_eq!(
        aim,
        SkillAim {
            target_id: String::new(),
            x: 5,
            y: 6
        }
    );
}

#[test]
fn unknown_skill_keeps_the_aimed_actor() {
    // Arrange
    let world = WorldSnapshot::default();
    let monster = actor("entity/npc/1", "enemy");

    // Act
    let aim = source_skill_aim(&world, "未知", Some(&monster), (5, 6));

    // Assert
    assert_eq!(aim.target_id, "entity/npc/1");
}

#[test]
fn untargeted_area_attack_lands_at_the_clicked_point_not_the_caster() {
    // Arrange: 牧野流星 is func 3 / 目标 0 / 运动 21 in data/skills.
    let world = world_with(
        "儒家/火系/002",
        SkillFunction::Attack,
        SkillTarget::SelfOrCasterArea,
    );

    // Act
    let aim = source_skill_aim(&world, "儒家/火系/002", None, (5, 6));

    // Assert
    assert_eq!(
        aim,
        SkillAim {
            target_id: String::new(),
            x: 5,
            y: 6
        }
    );
}

#[test]
fn untargeted_area_attack_aimed_at_a_monster_lands_on_it_without_an_id() {
    // Arrange
    let world = world_with(
        "儒家/火系/002",
        SkillFunction::Attack,
        SkillTarget::SelfOrCasterArea,
    );
    let monster = actor("entity/npc/1", "enemy");

    // Act
    let aim = source_skill_aim(&world, "儒家/火系/002", Some(&monster), (5, 6));

    // Assert
    assert_eq!(
        aim,
        SkillAim {
            target_id: String::new(),
            x: 50,
            y: 60
        }
    );
}

#[test]
fn teleport_enhance_skill_keeps_clicked_point_not_caster() {
    // Arrange: 移行幻影 (释家/密宗/015) is Enhance + 目标 0 + effects["move"]=100.
    let mut world = world_with(
        "释家/密宗/015",
        SkillFunction::Enhance,
        SkillTarget::SelfOrCasterArea,
    );
    std::sync::Arc::make_mut(&mut world.skill_defs)[0]
        .levels
        .push(crate::SkillLevel {
            effects: vec![("move".into(), 100)],
            ..Default::default()
        });

    // Act
    let aim = source_skill_aim(&world, "释家/密宗/015", None, (1320, 2140));

    // Assert: teleports toward cursor point, never own (1000, 2000).
    assert_eq!(
        aim,
        SkillAim {
            target_id: String::new(),
            x: 1320,
            y: 2140
        }
    );
}
