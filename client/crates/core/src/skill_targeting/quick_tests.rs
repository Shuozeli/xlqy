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

#[test]
fn ui_locked_target_persists_for_skill_casts_when_melee_combat_is_none() {
    // Arrange: server clears `world.combat` (melee target) on the first skill cast,
    // while `model.locked_target_id` keeps the locked `m_Spc.m_Npc`.
    let mut world = world_with("道家/剑术/001", SkillFunction::Attack, SkillTarget::Entity);
    let mut monster = actor("entity/npc/locked", "enemy");
    monster.x = 1140;
    monster.y = 2080;
    world.entities.push(monster);
    assert!(world.combat.is_none());

    // Act: cursor moved onto blank ground (1300, 2100), no hover.
    let aim = source_quick_skill_aim_with_locked(
        &world,
        "道家/剑术/001",
        None,
        Some("entity/npc/locked"),
        Some((1300, 2100)),
    );

    // Assert: keeps targeting the locked monster instead of failing with target-required.
    assert_eq!(
        (aim.target_id.as_str(), aim.x, aim.y),
        ("entity/npc/locked", 1140, 2080)
    );
}

#[test]
fn relive_skill_can_lock_and_aim_at_a_dead_player() {
    // Arrange
    let mut world = world_with("道家/符术/010", SkillFunction::Relive, SkillTarget::Entity);
    let mut dead_ally = actor("entity/player/队友", "player");
    dead_ally.state = 8;
    dead_ally.x = 1090;
    dead_ally.y = 2020;
    world.entities.push(dead_ally.clone());

    // Act
    let aim = source_quick_skill_aim_with_locked(
        &world,
        "道家/符术/010",
        Some(&dead_ally),
        None,
        Some((1300, 2100)),
    );

    // Assert
    assert!(is_skill_lockable_actor(&world, "道家/符术/010", &dead_ally));
    assert_eq!(
        (aim.target_id.as_str(), aim.x, aim.y),
        ("entity/player/队友", 1090, 2020)
    );
}
