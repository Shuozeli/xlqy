use super::*;
use crate::ui::{Entity, EntityInteraction, WorldSnapshot};

const DEAD_STATE: i64 = 8;
/// Camera that puts world (1000, 1050) at source (400, 350).
const CAMERA: Vec2 = Vec2::new(1000.0, 1000.0);
/// A source point inside the hover box of an actor at world (1000, 1050).
const OVER_ACTOR: MouseSpot = MouseSpot::World(400.0, 310.0);

fn actor(id: &str, kind: &str, name: &str, interaction: EntityInteraction) -> Entity {
    Entity {
        id: id.into(),
        kind: kind.into(),
        name: name.into(),
        interaction,
        hp: 10,
        hp_max: 10,
        x: 1000,
        y: 1050,
        ..Default::default()
    }
}

fn corpse(id: &str, name: &str) -> Entity {
    Entity {
        hp: 0,
        state: DEAD_STATE,
        ..actor(id, "enemy", name, EntityInteraction::PassiveAttack)
    }
}

fn world_of(entities: Vec<Entity>) -> WorldSnapshot {
    WorldSnapshot {
        entities,
        ..Default::default()
    }
}

#[test]
fn a_living_monster_under_the_mouse_is_selected() {
    // Arrange
    let world = world_of(vec![actor(
        "enemy/1",
        "enemy",
        "山鸡",
        EntityInteraction::PassiveAttack,
    )]);

    // Act
    let selected = next_selection(None, &world, &crate::object_selection::ActorFrames::default(), CAMERA, OVER_ACTOR);

    // Assert
    assert_eq!(selected.as_deref(), Some("enemy/1"));
}

#[test]
fn a_peelable_corpse_under_the_mouse_is_selected() {
    // Arrange
    let world = world_of(vec![corpse("enemy/2", "野兔")]);

    // Act
    let selected = next_selection(None, &world, &crate::object_selection::ActorFrames::default(), CAMERA, OVER_ACTOR);

    // Assert
    assert_eq!(selected.as_deref(), Some("enemy/2"));
}

#[test]
fn an_unpeelable_corpse_is_never_selected() {
    // Arrange
    let world = world_of(vec![corpse("enemy/3", "无剥取怪物")]);

    // Act
    let selected = next_selection(None, &world, &crate::object_selection::ActorFrames::default(), CAMERA, OVER_ACTOR);

    // Assert
    assert_eq!(selected, None);
}

#[test]
fn an_unpeelable_corpse_lets_the_selection_fall_through_to_the_actor_beneath() {
    // Arrange
    let mut beneath = actor("npc/1", "npc", "郎中", EntityInteraction::Talk);
    beneath.y = 1060;
    let world = world_of(vec![corpse("enemy/3", "无剥取怪物"), beneath]);

    // Act
    let selected = next_selection(None, &world, &crate::object_selection::ActorFrames::default(), CAMERA, OVER_ACTOR);

    // Assert
    assert_eq!(selected.as_deref(), Some("npc/1"));
}

#[test]
fn talk_npcs_ground_items_gather_nodes_and_players_are_selectable_like_the_source() {
    for (kind, interaction) in [
        ("npc", EntityInteraction::Talk),
        ("floor_item", EntityInteraction::Item),
        ("gather", EntityInteraction::Gather),
        ("task", EntityInteraction::Item),
        ("player", EntityInteraction::Unspecified),
        ("pet", EntityInteraction::Unspecified),
    ] {
        // Arrange
        let world = world_of(vec![actor("target", kind, "目标", interaction)]);

        // Act
        let selected = next_selection(None, &world, &crate::object_selection::ActorFrames::default(), CAMERA, OVER_ACTOR);

        // Assert
        assert_eq!(selected.as_deref(), Some("target"), "{kind}");
    }
}

#[test]
fn moving_the_mouse_off_the_actor_clears_the_selection() {
    // Arrange
    let world = world_of(vec![actor(
        "enemy/1",
        "enemy",
        "山鸡",
        EntityInteraction::PassiveAttack,
    )]);

    // Act
    let selected = next_selection(
        Some("enemy/1".into()),
        &world,
        &crate::object_selection::ActorFrames::default(),
        CAMERA,
        MouseSpot::World(100.0, 100.0),
    );

    // Assert
    assert_eq!(selected, None);
}

#[test]
fn leaving_the_game_plane_clears_the_selection() {
    // Arrange
    let world = world_of(vec![actor(
        "enemy/1",
        "enemy",
        "山鸡",
        EntityInteraction::PassiveAttack,
    )]);

    // Act
    let selected = next_selection(Some("enemy/1".into()), &world, &crate::object_selection::ActorFrames::default(), CAMERA, MouseSpot::Away);

    // Assert
    assert_eq!(selected, None);
}

#[test]
fn a_ui_window_under_the_mouse_keeps_the_previous_selection_like_select_object() {
    // Arrange
    let world = world_of(vec![actor(
        "enemy/1",
        "enemy",
        "山鸡",
        EntityInteraction::PassiveAttack,
    )]);

    // Act
    let selected = next_selection(
        Some("enemy/1".into()),
        &world,
        &crate::object_selection::ActorFrames::default(),
        CAMERA,
        MouseSpot::OverWindow,
    );

    // Assert
    assert_eq!(selected.as_deref(), Some("enemy/1"));
}

#[test]
fn a_kept_selection_is_dropped_once_it_stops_being_selectable() {
    // Arrange
    let world = world_of(vec![corpse("enemy/3", "无剥取怪物")]);

    // Act
    let selected = next_selection(
        Some("enemy/3".into()),
        &world,
        &crate::object_selection::ActorFrames::default(),
        CAMERA,
        MouseSpot::OverWindow,
    );

    // Assert
    assert_eq!(selected, None);
}

#[test]
fn stealthed_player_is_unselectable_until_viewer_has_find_hide() {
    // Arrange
    let mut hidden_player = actor(
        "entity/player/刺客",
        "player",
        "刺客",
        EntityInteraction::Unspecified,
    );
    hidden_player.hidden = true;
    let mut world = world_of(vec![hidden_player]);

    // Act & Assert: hidden without EFFECT_FIND_HIDE is rejected by PtInObj.
    assert_eq!(next_selection(None, &world, &crate::object_selection::ActorFrames::default(), CAMERA, OVER_ACTOR), None);

    // Act & Assert: EFFECT_FIND_HIDE reveals the player for selection.
    world.control.find_hide_seconds = 5;
    assert_eq!(
        next_selection(None, &world, &crate::object_selection::ActorFrames::default(), CAMERA, OVER_ACTOR).as_deref(),
        Some("entity/player/刺客")
    );
}

#[test]
fn a_ground_item_is_selected_before_an_overlapping_npc_and_player() {
    // Arrange: all three boxes contain the cursor; the item is listed last.
    let mut item = actor("item/1", "item", "金疮药", EntityInteraction::Item);
    item.y = 1070;
    let world = world_of(vec![
        actor("player/1", "player", "路人", EntityInteraction::Unspecified),
        actor("enemy/1", "enemy", "山鸡", EntityInteraction::PassiveAttack),
        item,
    ]);

    // Act
    let selected = next_selection(None, &world, &crate::object_selection::ActorFrames::default(), CAMERA, OVER_ACTOR);

    // Assert
    assert_eq!(selected.as_deref(), Some("item/1"));
}

#[test]
fn an_npc_is_selected_before_an_overlapping_player() {
    // Arrange
    let world = world_of(vec![
        actor("player/1", "player", "路人", EntityInteraction::Unspecified),
        actor("npc/1", "npc", "郎中", EntityInteraction::Talk),
    ]);

    // Act
    let selected = next_selection(None, &world, &crate::object_selection::ActorFrames::default(), CAMERA, OVER_ACTOR);

    // Assert
    assert_eq!(selected.as_deref(), Some("npc/1"));
}

#[test]
fn the_name_strip_above_the_body_box_selects_the_actor() {
    // Arrange: feet at source (400, 350); the 4-character name strip spans
    // x 376..424 and y 258..270 (`m_Y - 12 - 80`).
    let world = world_of(vec![actor(
        "enemy/1",
        "enemy",
        "大山鸡王",
        EntityInteraction::PassiveAttack,
    )]);

    // Act
    let selected = next_selection(None, &world, &crate::object_selection::ActorFrames::default(), CAMERA, MouseSpot::World(420.0, 264.0));

    // Assert
    assert_eq!(selected.as_deref(), Some("enemy/1"));
}

#[test]
fn a_point_outside_the_source_body_box_selects_nothing() {
    // Arrange: 25 px right of the feet is outside the 40 px wide body box.
    let world = world_of(vec![actor(
        "enemy/1",
        "enemy",
        "山鸡",
        EntityInteraction::PassiveAttack,
    )]);

    // Act
    let selected = next_selection(None, &world, &crate::object_selection::ActorFrames::default(), CAMERA, MouseSpot::World(425.0, 310.0));

    // Assert
    assert_eq!(selected, None);
}
