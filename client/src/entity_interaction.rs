//! What a click on a world entity does (source KmObj::PtInObj /
//! KmGame::OpenItem): talk, attack, harvest, pick up, skin or open.

use crate::{corpse_peeling, ui};

/// A world click with the hero's context: besides [`entity_interaction`], a
/// clicked player is attacked when the client `IsCanPk` passes
/// (`KmNpc::DoWithObject`, blade2/src/KmNpc.cpp:1215-1219) and followed
/// otherwise. The server validates every basic attack again.
pub(crate) fn world_entity_interaction(
    world: &ui::WorldSnapshot,
    entity: &ui::Entity,
) -> Option<&'static str> {
    entity_interaction(entity).or_else(|| {
        // The server resolves player basic attacks only (no player pets).
        (entity.kind == "player" && xlqy_core::pk_mode::can_pk(world, entity)).then_some("attack")
    })
}

pub(crate) fn entity_interaction(entity: &ui::Entity) -> Option<&'static str> {
    // Source KmGame::OpenItem requires `m_State != NPC_DIE`.
    if corpse_peeling::is_dead_task_object(entity) {
        return None;
    }
    // Source KmObj::PtInObj: only a peelable corpse is clickable at all.
    if corpse_peeling::is_dead_enemy(entity) {
        return corpse_peeling::is_peelable_corpse(entity).then_some("skin");
    }
    match entity.interaction {
        ui::EntityInteraction::Talk => Some("talk"),
        ui::EntityInteraction::PassiveAttack | ui::EntityInteraction::ActiveAttack => {
            Some("attack")
        }
        ui::EntityInteraction::Dig | ui::EntityInteraction::Gather => Some("harvest"),
        ui::EntityInteraction::Item if entity.kind == "corpse" => Some("skin"),
        ui::EntityInteraction::Item if entity.kind == "task" => Some("open-treasure"),
        ui::EntityInteraction::Item => Some("pickup"),
        ui::EntityInteraction::Unspecified => match entity.kind.as_str() {
            "enemy" => Some("attack"),
            "item" | "floor_item" => Some("pickup"),
            "npc" => Some("talk"),
            "gather" | "dig" => Some("harvest"),
            "corpse" => Some("skin"),
            _ => None,
        },
    }
}

/// Whether a walk-then-act resource click (剥取 / 采集 / 挖矿) still has its
/// target. Source `KmGame::DeleteSpcObj` (GameClient GameMain.cpp:4146-4147)
/// clears `m_Spc.m_Object` when the clicked object leaves the map, and a
/// corpse peeled by someone else is relocated and revived (`InitNpcPos` in
/// GameServer `SendSpcPeelItem`), so it is no longer a peelable corpse. The
/// approach then must not fire a request that can only be refused. The
/// same holds for a basic attack whose monster died or left the map. Other
/// pending actions keep their own source rules.
pub(crate) fn pending_entity_action_valid(
    world: &ui::WorldSnapshot,
    action: &str,
    entity_id: &str,
) -> bool {
    if action == "attack" {
        // A monster killed (by a skill, a teammate) or removed while the
        // approach runs is no longer an `m_Object`: the source never swings
        // at it, and a held dead or vanished target must not survive.
        return world
            .entities
            .iter()
            .find(|entity| entity.id == entity_id)
            .and_then(|entity| world_entity_interaction(world, entity))
            == Some("attack");
    }
    if !matches!(action, "skin" | "harvest") {
        return true;
    }
    world
        .entities
        .iter()
        .find(|entity| entity.id == entity_id)
        .and_then(entity_interaction)
        == Some(action)
}

#[cfg(test)]
mod tests {
    use super::pending_entity_action_valid;

    fn world_with(entities: Vec<xlqy_core::Entity>) -> xlqy_core::WorldSnapshot {
        xlqy_core::WorldSnapshot {
            entities,
            ..Default::default()
        }
    }

    fn corpse(id: &str) -> xlqy_core::Entity {
        xlqy_core::Entity {
            id: id.into(),
            name: "野兔".into(),
            kind: "corpse".into(),
            interaction: xlqy_core::EntityInteraction::PassiveAttack,
            ..Default::default()
        }
    }

    #[test]
    fn pending_skin_survives_while_the_corpse_is_still_peelable() {
        // Arrange
        let world = world_with(vec![corpse("corpse-1")]);

        // Act
        let valid = pending_entity_action_valid(&world, "skin", "corpse-1");

        // Assert
        assert!(valid);
    }

    #[test]
    fn pending_skin_is_cancelled_when_the_corpse_disappears() {
        // Arrange
        let world = world_with(vec![corpse("corpse-2")]);

        // Act
        let valid = pending_entity_action_valid(&world, "skin", "corpse-1");

        // Assert
        assert!(!valid);
    }

    #[test]
    fn pending_skin_is_cancelled_when_the_corpse_was_taken_and_revived() {
        // Arrange
        let mut revived = corpse("corpse-1");
        revived.kind = "enemy".into();
        revived.hp = 40;
        revived.hp_max = 40;
        let world = world_with(vec![revived]);

        // Act
        let valid = pending_entity_action_valid(&world, "skin", "corpse-1");

        // Assert
        assert!(!valid);
    }

    fn player(pk: i64) -> xlqy_core::Entity {
        xlqy_core::Entity {
            id: "entity/player/乙".into(),
            name: "乙".into(),
            kind: "player".into(),
            level: 40,
            pk,
            ..Default::default()
        }
    }

    #[test]
    fn clicking_a_duelling_player_while_duelling_attacks() {
        // Arrange
        let mut world = world_with(vec![player(1)]);
        world.char.pk_mode = 1;

        // Act
        let action = super::world_entity_interaction(&world, &world.entities[0]);

        // Assert
        assert_eq!(action, Some("attack"));
    }

    #[test]
    fn clicking_a_player_who_cannot_be_attacked_only_follows() {
        // Arrange
        let mut world = world_with(vec![player(1)]);
        world.char.pk_mode = 2;

        // Act
        let action = super::world_entity_interaction(&world, &world.entities[0]);

        // Assert
        assert_eq!(action, None);
    }

    fn monster(id: &str, hp: i64) -> xlqy_core::Entity {
        xlqy_core::Entity {
            id: id.into(),
            name: "花蝴蝶".into(),
            kind: "enemy".into(),
            hp,
            hp_max: 72,
            interaction: xlqy_core::EntityInteraction::PassiveAttack,
            ..Default::default()
        }
    }

    #[test]
    fn pending_attack_survives_while_the_monster_lives() {
        // Arrange
        let world = world_with(vec![monster("花蝴蝶/0069", 72)]);

        // Act
        let valid = pending_entity_action_valid(&world, "attack", "花蝴蝶/0069");

        // Assert
        assert!(valid);
    }

    #[test]
    fn pending_attack_is_dropped_when_the_monster_dies() {
        // Arrange: killed by a skill while the approach was still running.
        let world = world_with(vec![monster("花蝴蝶/0069", 0)]);

        // Act
        let valid = pending_entity_action_valid(&world, "attack", "花蝴蝶/0069");

        // Assert
        assert!(!valid);
    }

    #[test]
    fn pending_attack_is_dropped_when_the_monster_vanishes() {
        // Arrange: source DeleteSpcObj clears m_Object.
        let world = world_with(Vec::new());

        // Act
        let valid = pending_entity_action_valid(&world, "attack", "花蝴蝶/0069");

        // Assert
        assert!(!valid);
    }

    #[test]
    fn non_resource_pending_actions_are_not_judged_here() {
        // Arrange
        let world = world_with(Vec::new());

        // Act
        let valid = pending_entity_action_valid(&world, "talk", "npc-1");

        // Assert
        assert!(valid);
    }
}
