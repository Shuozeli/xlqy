//! Keep isolated visual fixtures compatible with normal save validation.

const PET_COMBAT_PREVIEW_PROTECTION_TICKS: i32 = 60;

pub(super) fn quick_skill_id(template: &crate::skills::SkillTemplate) -> &str {
    match crate::skills::source_skill_function(template) {
        Some(function) if function.active_cast_rejection().is_none() => &template.id,
        _ => "",
    }
}

/// Keep the ordinary actor preview close, but place the first pet-combat
/// candidate outside the NPC's magic range and inside its target-loss
/// boundary. The reachable-position resolver below may choose another
/// candidate in the same band when source terrain disconnects this one.
pub(super) fn actor_preview_offset(pet_combat: bool, lethal_preview: bool) -> (u16, u16) {
    if lethal_preview {
        (96, 16)
    } else if pet_combat {
        (384, 0)
    } else {
        (160, 48)
    }
}

/// Resolve a debug-only combat start which can actually reach the equipped
/// pet through the selected client's source pathfinder. Merely snapping a
/// requested point to a passable cell is insufficient: a disconnected island
/// yields one short run delta followed by Stand, so a browser can miss the
/// real locomotion projection entirely.
pub(super) fn pet_combat_preview_position(
    passability: &crate::passability::PassabilityMap,
    map_id: &str,
    target_x: u16,
    target_y: u16,
) -> Option<(u16, u16)> {
    let candidates = [
        (384, 0),
        (-384, 0),
        (352, 96),
        (352, -96),
        (-352, 96),
        (-352, -96),
    ];
    for (offset_x, offset_y) in candidates {
        let requested_x = i32::from(target_x).checked_add(offset_x)?;
        let requested_y = i32::from(target_y).checked_add(offset_y)?;
        let Ok(requested_x) = u16::try_from(requested_x) else {
            continue;
        };
        let Ok(requested_y) = u16::try_from(requested_y) else {
            continue;
        };
        let Some((x, y)) =
            passability.nearest_passable_point(map_id, requested_x, requested_y, false)
        else {
            continue;
        };
        let dx = x.abs_diff(target_x);
        let dy = y.abs_diff(target_y);
        if dx <= crate::world::SOURCE_NPC_MAGIC_RANGE_X
            || dx >= crate::world::SOURCE_NPC_TARGET_LOSS_X
            || dy >= crate::world::SOURCE_NPC_TARGET_LOSS_Y
        {
            continue;
        }
        let Some(path) = passability.find_source_path(map_id, x, y, target_x, target_y, false)
        else {
            continue;
        };
        if path.waypoints.is_empty()
            || path.effective_end.0.abs_diff(target_x)
                > crate::world::SOURCE_BASIC_ATTACK_APPROACH_X
            || path.effective_end.1.abs_diff(target_y)
                > crate::world::SOURCE_BASIC_ATTACK_APPROACH_Y
        {
            continue;
        }
        return Some((x, y));
    }
    None
}

/// Resolve a one-hit death preview inside the source physical action
/// rectangle without placing it across a wall. The production basic-attack
/// validator checks the same straight obstacle segment, so a fixed offset can
/// become unkillable when an earlier browser fixture leaves the player beside
/// source terrain.
pub(super) fn lethal_preview_position(
    passability: &crate::passability::PassabilityMap,
    map_id: &str,
    player_x: u16,
    player_y: u16,
) -> Option<(u16, u16)> {
    let candidates = [
        (96, 16),
        (-96, 16),
        (96, -16),
        (-96, -16),
        (64, 32),
        (-64, 32),
        (64, -32),
        (-64, -32),
    ];
    for (offset_x, offset_y) in candidates {
        let requested_x = i32::from(player_x).checked_add(offset_x)?;
        let requested_y = i32::from(player_y).checked_add(offset_y)?;
        let Ok(x) = u16::try_from(requested_x) else {
            continue;
        };
        let Ok(y) = u16::try_from(requested_y) else {
            continue;
        };
        if x.abs_diff(player_x) > crate::world::SOURCE_ENTITY_ACTION_RANGE_X
            || y.abs_diff(player_y) > crate::world::SOURCE_ENTITY_ACTION_RANGE_Y
            || !passability.is_passable(map_id, x, y, false)
            || !passability.is_segment_passable(map_id, player_x, player_y, x, y, false)
        {
            continue;
        }
        return Some((x, y));
    }
    None
}

/// Let a source NPC complete its own ordinary AI action before a high-level
/// starter pet can retire the debug-only preview. The regular combat resolver
/// still applies the pet hit, but source attack immunity reduces that hit to
/// the attacker's level. The active-NPC timer removes this protection without
/// changing the shared source template or the durable pet.
pub(super) fn protect_pet_combat_preview(effects: &mut xlqy3_shared::models::RuntimeEffects) {
    effects.timers[crate::effects::TIMER_IMMUNITY] =
        effects.timers[crate::effects::TIMER_IMMUNITY].max(PET_COMBAT_PREVIEW_PROTECTION_TICKS);
}

/// Arm only an already visible, stationary debug-showcase actor. The caller
/// is an authenticated session, not the debug HTTP router: the equipped pet
/// must belong to that session's character. This intentionally does not
/// replace, relocate, or broadcast the enemy; the ordinary AI emits its own
/// Stand-to-Run change on a later source tick.
pub(super) fn engage_existing_showcase_pet_combat(
    world: &mut crate::world::World,
    player: &xlqy3_shared::models::PlayerState,
    actor_id: &str,
    expected_x: u16,
    expected_y: u16,
) -> anyhow::Result<()> {
    use xlqy3_shared::models::{EntityInteraction, EntityKind, EntityState, NpcTargetKind};

    anyhow::ensure!(world.debug_simulation, "debug actor engagement is disabled");
    anyhow::ensure!(
        !player.actor.dead && player.pools.life > 0,
        "authenticated pet owner is not alive"
    );
    anyhow::ensure!(
        actor_id.starts_with("entity/npc-spawn/debug-combat-showcase/")
            && actor_id.ends_with("/000"),
        "existing actor must be one debug showcase source enemy"
    );
    let map = world
        .maps
        .get(&player.location.map)
        .ok_or_else(|| anyhow::anyhow!("debug actor map is not loaded"))?;
    let actor_index = map
        .npcs
        .iter()
        .position(|npc| npc.id == actor_id)
        .ok_or_else(|| anyhow::anyhow!("expected debug actor id was not found"))?;
    let actor = &map.npcs[actor_index];
    anyhow::ensure!(
        actor
            .spawn_id
            .starts_with("npc-spawn/debug-combat-showcase/")
            && actor.id == format!("entity/{}", actor.spawn_id)
            && actor.entity_kind == EntityKind::Enemy
            && matches!(
                actor.interaction,
                EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack
            ),
        "expected actor is not an attackable source showcase enemy"
    );
    anyhow::ensure!(
        actor.x == expected_x && actor.y == expected_y,
        "expected debug actor coordinates changed"
    );
    anyhow::ensure!(
        actor.state == EntityState::Stand
            && actor.is_alive()
            && !actor.active_ai
            && actor.target_player.is_empty(),
        "existing debug actor is not idle and standing"
    );
    let mut owned_pets = map.npcs.iter().enumerate().filter(|(_, npc)| {
        npc.entity_kind == EntityKind::Pet && npc.owner_name == player.name && npc.is_alive()
    });
    let (pet_index, pet) = owned_pets
        .next()
        .ok_or_else(|| anyhow::anyhow!("authenticated owner has no living equipped pet"))?;
    anyhow::ensure!(
        owned_pets.next().is_none(),
        "authenticated owner has more than one living equipped pet"
    );
    anyhow::ensure!(
        pet.owned_target_id.is_empty(),
        "equipped pet is already engaged"
    );
    let dx = expected_x.abs_diff(pet.x);
    let dy = expected_y.abs_diff(pet.y);
    anyhow::ensure!(
        dx > crate::world::SOURCE_NPC_MAGIC_RANGE_X
            && dx < crate::world::SOURCE_NPC_TARGET_LOSS_X
            && dy < crate::world::SOURCE_NPC_TARGET_LOSS_Y,
        "equipped pet is outside the source Run engagement band"
    );
    let path = world
        .data
        .passability
        .find_source_path(
            &player.location.map,
            expected_x,
            expected_y,
            pet.x,
            pet.y,
            false,
        )
        .ok_or_else(|| anyhow::anyhow!("showcase enemy cannot reach the equipped pet"))?;
    anyhow::ensure!(
        !path.waypoints.is_empty()
            && path.effective_end.0.abs_diff(pet.x) <= crate::world::SOURCE_BASIC_ATTACK_APPROACH_X
            && path.effective_end.1.abs_diff(pet.y) <= crate::world::SOURCE_BASIC_ATTACK_APPROACH_Y,
        "showcase enemy has no source-reachable pet route"
    );

    // All fallible gates precede both mutations: a rejected fixture cannot
    // leave a half-engaged enemy or pet behind in the shared map.
    let map = world
        .maps
        .get_mut(&player.location.map)
        .expect("validated map");
    map.npcs[pet_index].owned_target_id = actor_id.to_owned();
    let actor = &mut map.npcs[actor_index];
    protect_pet_combat_preview(&mut actor.effects);
    actor.target_player.clone_from(&player.name);
    actor.target_kind = NpcTargetKind::Pet;
    actor.active_ai = true;
    Ok(())
}

#[cfg(test)]
mod tests {
    fn existing_showcase_fixture() -> (
        crate::world::World,
        xlqy3_shared::models::PlayerState,
        String,
        (u16, u16),
    ) {
        use std::collections::HashMap;
        use xlqy3_shared::models::{EntityInteraction, EntityKind, NpcTemplate, PlayerState};

        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map("test", 32, 32, vec![0; 32 * 32]);
        let name = "蓝灵兽";
        let mut world = crate::world::World::new(
            HashMap::from([(
                crate::world::template_id_for_name(name),
                NpcTemplate {
                    name: name.into(),
                    entity_kind: EntityKind::Enemy,
                    interaction: EntityInteraction::PassiveAttack,
                    life_max: 5000,
                    ..Default::default()
                },
            )]),
            crate::skills::SkillCatalogue::default(),
            passability,
            crate::mounts::MountCatalogue::default(),
        );
        world.debug_simulation = true;
        world
            .maps
            .insert("test".into(), crate::world::MapInstance::new("test".into()));
        world
            .replace_debug_combat_showcase("test", name, 912 + 392, 320, 1, true)
            .unwrap();
        let actor_id = format!("entity/npc-spawn/debug-combat-showcase/{name}/000");
        let map = world.maps.get_mut("test").unwrap();
        let actor_point = (map.npcs[0].x, map.npcs[0].y);
        let mut pet = map.npcs[0].clone();
        pet.id = "entity/pet/VacPet".into();
        pet.spawn_id = "pet/VacPet".into();
        pet.entity_kind = EntityKind::Pet;
        pet.owner_name = "VacPet".into();
        pet.x = actor_point.0 - 384;
        pet.y = actor_point.1 - 32;
        map.npcs.push(pet);
        let player = PlayerState {
            name: "VacPet".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "test".into(),
                x: actor_point.0 - 384,
                y: actor_point.1 - 32,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 100,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        (world, player, actor_id, actor_point)
    }

    #[test]
    fn existing_showcase_engagement_preserves_actor_identity_and_coordinates() {
        // Arrange
        use xlqy3_shared::models::{EntityState, NpcTargetKind};
        let (mut world, player, id, (x, y)) = existing_showcase_fixture();
        let original = world.maps["test"].npcs[0].clone();

        // Act
        super::engage_existing_showcase_pet_combat(&mut world, &player, &id, x, y).unwrap();

        // Assert
        let map = &world.maps["test"];
        assert_eq!(map.npcs.len(), 2);
        let actor = &map.npcs[0];
        assert_eq!(
            (&actor.id, actor.x, actor.y, actor.hp),
            (&original.id, original.x, original.y, original.hp)
        );
        assert_eq!(actor.state, EntityState::Stand);
        assert!(actor.active_ai);
        assert_eq!(actor.target_kind, NpcTargetKind::Pet);
        assert_eq!(actor.target_player, player.name);
        assert_eq!(map.npcs[1].owned_target_id, id);
    }

    #[test]
    fn existing_showcase_engagement_rejects_wrong_identity_without_partial_mutation() {
        // Arrange
        let (mut world, player, id, (x, y)) = existing_showcase_fixture();
        let wrong_id = id.replace("蓝灵兽", "九尾狐妖");

        // Act
        let result =
            super::engage_existing_showcase_pet_combat(&mut world, &player, &wrong_id, x, y);

        // Assert
        assert!(result.is_err());
        assert!(!world.maps["test"].npcs[0].active_ai);
        assert!(world.maps["test"].npcs[1].owned_target_id.is_empty());
    }

    #[test]
    fn existing_showcase_engagement_rejects_wrong_coordinates() {
        // Arrange
        let (mut world, player, id, (x, y)) = existing_showcase_fixture();

        // Act
        let result = super::engage_existing_showcase_pet_combat(&mut world, &player, &id, x + 1, y);

        // Assert
        assert!(result.is_err());
        assert!(!world.maps["test"].npcs[0].active_ai);
        assert!(world.maps["test"].npcs[1].owned_target_id.is_empty());
    }

    #[test]
    fn existing_showcase_engagement_rejects_actor_already_running() {
        // Arrange
        use xlqy3_shared::models::EntityState;
        let (mut world, player, id, (x, y)) = existing_showcase_fixture();
        world.maps.get_mut("test").unwrap().npcs[0].state = EntityState::Run;

        // Act
        let result = super::engage_existing_showcase_pet_combat(&mut world, &player, &id, x, y);

        // Assert
        assert!(result.is_err());
        assert!(!world.maps["test"].npcs[0].active_ai);
        assert!(world.maps["test"].npcs[1].owned_target_id.is_empty());
    }

    #[test]
    fn existing_showcase_engagement_requires_debug_mode() {
        // Arrange
        let (mut world, player, id, (x, y)) = existing_showcase_fixture();
        world.debug_simulation = false;

        // Act
        let result = super::engage_existing_showcase_pet_combat(&mut world, &player, &id, x, y);

        // Assert
        assert!(result.is_err());
        assert!(!world.maps["test"].npcs[0].active_ai);
        assert!(world.maps["test"].npcs[1].owned_target_id.is_empty());
    }

    #[test]
    fn existing_showcase_engagement_requires_authenticated_pet_owner() {
        // Arrange
        let (mut world, mut player, id, (x, y)) = existing_showcase_fixture();
        player.name = "OtherCharacter".into();

        // Act
        let result = super::engage_existing_showcase_pet_combat(&mut world, &player, &id, x, y);

        // Assert
        assert!(result.is_err());
        assert!(!world.maps["test"].npcs[0].active_ai);
        assert!(world.maps["test"].npcs[1].owned_target_id.is_empty());
    }

    #[test]
    fn debug_fixture_never_places_life_or_passive_skills_in_quick_slots() {
        // Arrange
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = crate::skills::SkillCatalogue::load_required(&root).unwrap();
        for (id, expected) in [("生活/采集", ""), ("道家/咒术/001", "道家/咒术/001")] {
            let template = catalogue.get_by_id(id).unwrap();
            // Act
            let actual = super::quick_skill_id(template);
            // Assert
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn pet_combat_preview_starts_between_magic_and_loss_boundaries() {
        // Arrange
        let normal = super::actor_preview_offset(false, false);
        let pet_combat = super::actor_preview_offset(true, false);

        // Assert
        assert!(normal.0 <= crate::world::SOURCE_NPC_MAGIC_RANGE_X);
        assert!(normal.1 <= crate::world::SOURCE_NPC_MAGIC_RANGE_Y);
        assert!(pet_combat.0 > crate::world::SOURCE_NPC_MAGIC_RANGE_X);
        assert!(pet_combat.0 < crate::world::SOURCE_NPC_TARGET_LOSS_X);
        assert!(pet_combat.1 < crate::world::SOURCE_NPC_TARGET_LOSS_Y);
    }

    #[test]
    fn pet_combat_preview_selects_a_source_reachable_start() {
        // Arrange
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map("test", 32, 32, vec![0; 32 * 32]);

        // Act
        let actual = super::pet_combat_preview_position(&passability, "test", 512, 256)
            .expect("reachable combat preview");
        let path = passability
            .find_source_path("test", actual.0, actual.1, 512, 256, false)
            .expect("source route");

        // Assert
        assert!(actual.0.abs_diff(512) > crate::world::SOURCE_NPC_MAGIC_RANGE_X);
        assert!(actual.0.abs_diff(512) < crate::world::SOURCE_NPC_TARGET_LOSS_X);
        assert!(!path.waypoints.is_empty());
        assert!(path.effective_end.0.abs_diff(512) <= crate::world::SOURCE_BASIC_ATTACK_APPROACH_X);
        assert!(path.effective_end.1.abs_diff(256) <= crate::world::SOURCE_BASIC_ATTACK_APPROACH_Y);
    }

    #[test]
    fn lethal_preview_keeps_its_close_range_contract() {
        // Arrange
        let pet_combat = true;
        let lethal_preview = true;

        // Act
        let offset = super::actor_preview_offset(pet_combat, lethal_preview);

        // Assert
        assert_eq!(offset, (96, 16));
    }

    #[test]
    fn lethal_preview_selects_a_passable_source_melee_segment() {
        // Arrange
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map("test", 32, 32, vec![0; 32 * 32]);

        // Act
        let actual = super::lethal_preview_position(&passability, "test", 512, 256)
            .expect("reachable lethal preview");

        // Assert
        assert_eq!(actual, (608, 272));
        assert!(actual.0.abs_diff(512) <= crate::world::SOURCE_ENTITY_ACTION_RANGE_X);
        assert!(actual.1.abs_diff(256) <= crate::world::SOURCE_ENTITY_ACTION_RANGE_Y);
        assert!(passability.is_segment_passable("test", 512, 256, actual.0, actual.1, false));
    }

    #[test]
    fn lethal_preview_uses_an_alternate_side_when_the_preferred_segment_is_blocked() {
        // Arrange
        let mut cells = vec![0; 32 * 32];
        cells[8 * 32 + 9] = crate::passability::MAP_OBST;
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map("test", 32, 32, cells);

        // Act
        let actual = super::lethal_preview_position(&passability, "test", 512, 256)
            .expect("alternate lethal preview");

        // Assert
        assert_eq!(actual, (416, 272));
        assert!(passability.is_segment_passable("test", 512, 256, actual.0, actual.1, false));
    }

    #[test]
    fn lethal_preview_finds_a_source_melee_segment_at_the_live_hangzhou_failure_position() {
        // Arrange
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let passability = crate::passability::PassabilityMap::load(&data);
        let player = (17_218, 11_741);

        // Act
        let actual = super::lethal_preview_position(&passability, "杭州城", player.0, player.1);

        // Assert
        let actual = actual.expect("reachable lethal preview at the browser failure position");
        assert!(actual.0.abs_diff(player.0) <= crate::world::SOURCE_ENTITY_ACTION_RANGE_X);
        assert!(actual.1.abs_diff(player.1) <= crate::world::SOURCE_ENTITY_ACTION_RANGE_Y);
        assert!(passability.is_passable("杭州城", actual.0, actual.1, false));
        assert!(passability.is_segment_passable(
            "杭州城",
            player.0,
            player.1,
            actual.0,
            actual.1,
            false,
        ));
    }

    #[test]
    fn pet_combat_preview_protection_is_runtime_only_and_outlives_browser_gate() {
        // Arrange
        let mut effects = xlqy3_shared::models::RuntimeEffects::default();

        // Act
        super::protect_pet_combat_preview(&mut effects);

        // Assert
        assert_eq!(
            effects.timers[crate::effects::TIMER_IMMUNITY],
            super::PET_COMBAT_PREVIEW_PROTECTION_TICKS
        );
        assert!(super::PET_COMBAT_PREVIEW_PROTECTION_TICKS > 45);
        assert!(effects.values.iter().all(|value| *value == 0));
    }
}
