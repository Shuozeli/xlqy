use super::tests::{actor, world_with};
use super::*;
use crate::{Combat, SkillFunction, SkillTarget};

const METEOR: &str = "儒家/火系/002";

fn meteor_world() -> crate::WorldSnapshot {
    world_with(METEOR, SkillFunction::Attack, SkillTarget::SelfOrCasterArea)
}

fn lock(world: &mut crate::WorldSnapshot, x: i64, y: i64) {
    let mut monster = actor("entity/npc/locked", "enemy");
    monster.x = x;
    monster.y = y;
    world.entities.push(monster);
    world.combat = Some(Combat {
        target_id: "entity/npc/locked".into(),
        ..Default::default()
    });
}

#[test]
fn hotkey_cast_without_target_uses_the_mouse_world_point() {
    // Arrange
    let world = meteor_world();

    // Act
    let aim = source_quick_skill_aim(&world, METEOR, None, Some((1300, 2100)));

    // Assert
    assert_eq!((aim.target_id.as_str(), aim.x, aim.y), ("", 1300, 2100));
}

#[test]
fn hotkey_cast_prefers_the_locked_target_over_the_mouse() {
    // Arrange
    let mut world = meteor_world();
    lock(&mut world, 1100, 2050);

    // Act
    let aim = source_quick_skill_aim(&world, METEOR, None, Some((1300, 2100)));

    // Assert
    assert_eq!((aim.x, aim.y), (1100, 2050));
}

#[test]
fn hovered_actor_overrides_the_locked_target() {
    // Arrange
    let mut world = meteor_world();
    lock(&mut world, 1100, 2050);
    let hovered = actor("entity/npc/hovered", "enemy");

    // Act
    let aim = source_quick_skill_aim(&world, METEOR, Some(&hovered), Some((1300, 2100)));

    // Assert
    assert_eq!((aim.x, aim.y), (50, 60));
}

#[test]
fn locked_target_beyond_the_source_range_falls_back_to_the_mouse() {
    // Arrange: the hero stands at (1000, 2000); KmNpc drops m_Npc past 400 px.
    let mut world = meteor_world();
    lock(&mut world, 1401, 2000);

    // Act
    let aim = source_quick_skill_aim(&world, METEOR, None, Some((1300, 2100)));

    // Assert
    assert_eq!((aim.x, aim.y), (1300, 2100));
}

#[test]
fn unknown_cursor_starts_from_the_hero() {
    // Arrange
    let world = meteor_world();

    // Act
    let aim = source_quick_skill_aim(&world, METEOR, None, None);

    // Assert
    assert_eq!((aim.x, aim.y), (1000, 2000));
}

const CATCH: &str = "生活/捕捉";

fn catch_world() -> crate::WorldSnapshot {
    // 捕捉宠物 is func 19 (CATCH) / 目标 0 / 运动 16 FIXED_REGION in data/skills:
    // the server catches the enemy inside the region at the cast point.
    world_with(CATCH, SkillFunction::Catch, SkillTarget::SelfOrCasterArea)
}

#[test]
fn catch_hotkey_on_a_hovered_monster_sends_its_point_not_the_caster() {
    // Arrange
    let world = catch_world();
    let mut monster = actor("entity/npc/pheasant", "enemy");
    monster.x = 1180;
    monster.y = 2040;

    // Act
    let aim = source_quick_skill_aim(&world, CATCH, Some(&monster), Some((1300, 2100)));

    // Assert
    assert_eq!((aim.target_id.as_str(), aim.x, aim.y), ("", 1180, 2040));
}

#[test]
fn catch_hotkey_without_hover_uses_the_locked_monster_point() {
    // Arrange
    let mut world = catch_world();
    lock(&mut world, 1100, 2050);

    // Act
    let aim = source_quick_skill_aim(&world, CATCH, None, Some((1300, 2100)));

    // Assert
    assert_eq!((aim.target_id.as_str(), aim.x, aim.y), ("", 1100, 2050));
}
