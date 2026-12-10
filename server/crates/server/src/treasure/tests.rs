use super::policy::{authorize, Target};
use xlqy3_shared::models::{EntityInteraction, EntityKind, EntityState, ItemSlot, PlayerState};

fn target() -> Target<'static> {
    Target {
        map: "试炼幻境",
        name: "一级宝箱",
        kind: EntityKind::TaskObject,
        interaction: EntityInteraction::Item,
        source_action: 3,
        source_class: 0,
        state: EntityState::Stand,
        x: 1024,
        y: 1024,
        ready_seconds: 5,
    }
}

fn player() -> PlayerState {
    PlayerState {
        location: xlqy3_shared::models::PlayerLocation {
            map: "试炼幻境".into(),
            x: 1024,
            y: 1024,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn key(name: &str, quantity: u16, expires_at_day: i32) -> ItemSlot {
    ItemSlot {
        name: name.into(),
        quantity,
        expires_at_day,
        ..Default::default()
    }
}

#[test]
fn missing_key_names_the_exact_required_key() {
    // Arrange
    let player = player();
    // Act
    let result = authorize(&player, &target(), 20000);
    // Assert
    assert_eq!(result.unwrap_err(), "需要『一级宝箱钥匙』才能打开宝箱");
    assert!(player.inventory.bag.iter().all(Option::is_none));
}

#[test]
fn exact_bag_key_authorizes_without_consuming_it_before_readiness() {
    // Arrange
    let mut player = player();
    player.inventory.bag[3] = Some(key("一级宝箱钥匙", 2, 20000));
    // Act
    let result = authorize(&player, &target(), 20000).unwrap();
    // Assert
    assert_eq!((result.key_slot, result.ready_seconds), (3, 5));
    assert_eq!(player.inventory.bag[3].as_ref().unwrap().quantity, 2);
}

#[test]
fn wrong_expired_empty_quick_and_cursor_keys_do_not_satisfy_carry_list() {
    // Arrange
    let mut player = player();
    player.inventory.bag[0] = Some(key("二级宝箱钥匙", 1, 0));
    player.inventory.bag[1] = Some(key("一级宝箱钥匙", 1, 19999));
    player.inventory.bag[2] = Some(key("一级宝箱钥匙", 0, 0));
    player.inventory.quick[0] = Some(key("一级宝箱钥匙", 1, 0));
    player.inventory.cursor = Some(key("一级宝箱钥匙", 1, 0));
    // Act
    let result = authorize(&player, &target(), 20000);
    // Assert
    assert_eq!(result.unwrap_err(), "需要『一级宝箱钥匙』才能打开宝箱");
}

#[test]
fn source_server_rectangle_is_inclusive_and_map_scoped() {
    for (x, y, map, accepted) in [
        (896, 960, "试炼幻境", true),
        (1152, 1088, "试炼幻境", true),
        (895, 1024, "试炼幻境", false),
        (1024, 1089, "试炼幻境", false),
        (1024, 1024, "杭州城", false),
    ] {
        // Arrange
        let mut player = player();
        player.location.x = x;
        player.location.y = y;
        player.location.map = map.into();
        player.inventory.bag[0] = Some(key("一级宝箱钥匙", 1, 0));
        // Act
        let result = authorize(&player, &target(), 20000);
        // Assert
        assert_eq!(result.is_ok(), accepted, "{x}, {y}, {map}: {result:?}");
    }
}

#[test]
fn opened_chest_is_rejected_before_key_lookup() {
    // Arrange
    let player = player();
    let mut target = target();
    target.state = EntityState::Dead;
    // Act
    let result = authorize(&player, &target, 20000);
    // Assert
    assert_eq!(result.unwrap_err(), "宝箱已经打开");
}

#[test]
fn corpse_and_other_resources_cannot_enter_treasure_flow() {
    for (kind, interaction, action) in [
        (EntityKind::Enemy, EntityInteraction::Item, 3),
        (EntityKind::TaskObject, EntityInteraction::Dig, 4),
        (EntityKind::TaskObject, EntityInteraction::Item, 0),
    ] {
        // Arrange
        let mut target = target();
        target.kind = kind;
        target.interaction = interaction;
        target.source_action = action;
        // Act
        let result = authorize(&player(), &target, 20000);
        // Assert
        assert_eq!(result.unwrap_err(), "目标不是可开启的宝箱");
    }
}
