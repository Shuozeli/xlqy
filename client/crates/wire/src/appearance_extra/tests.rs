use super::*;

fn item(slot: i64, item_class: i64) -> ItemInstance {
    ItemInstance {
        i: slot,
        name: "item".into(),
        item_class,
        ..Default::default()
    }
}

#[test]
fn plain_projection_keeps_the_legacy_extra_bytes() {
    // Arrange
    let (cloth, weapon) = (0x0002, 0x0007);

    // Act
    let extra = sprite_extra(cloth, weapon, 0, 0);

    // Assert
    assert_eq!(extra, "cloth=2&weapon=7");
}

#[test]
fn divine_equipment_appends_both_class_keys() {
    // Arrange
    let equip = [item(5, 2), item(7, 4)];

    // Act
    let (cloth_class, weapon_class) = own_classes(&equip, 3, 9);
    let extra = sprite_extra(3, 9, cloth_class, weapon_class);

    // Assert
    assert_eq!(extra, "cloth=3&weapon=9&cloth_class=2&weapon_class=4");
}

#[test]
fn transformation_wedding_and_missing_weapon_hide_the_effects() {
    // Arrange
    let equip = [item(5, 4), item(7, 4)];

    // Act
    let transformed = own_classes(&equip, (3 << 8) | 2, 0);
    let wedding = own_classes(&equip, (8 << 8) | 1, 9);
    let unarmed = own_classes(&equip, 2, 0);

    // Assert
    assert_eq!(transformed, (0, 0));
    assert_eq!(wedding, (0, 0));
    assert_eq!(unarmed, (4, 0));
}

#[test]
fn replacing_classes_keeps_the_mount_projection() {
    // Arrange
    let extra = "cloth=1&weapon=3&weapon_class=1";

    // Act
    let replaced = with_classes(extra, 3, 0);

    // Assert
    assert_eq!(replaced, "cloth=1&weapon=3&cloth_class=3");
}

#[test]
fn refreshing_a_mount_extra_reads_its_own_weapon_projection() {
    // Arrange
    let equip = [item(5, 1), item(7, 3)];

    // Act
    let armed = refresh_own("cloth=2&weapon=4", &equip);
    let unarmed = refresh_own("cloth=2&weapon=0&weapon_class=3", &equip);

    // Assert
    assert_eq!(armed, "cloth=2&weapon=4&cloth_class=1&weapon_class=3");
    assert_eq!(unarmed, "cloth=2&weapon=0&cloth_class=1");
}

fn spawned_player(cloth_class: u8, weapon_class: u8) -> Vec<u8> {
    use crate::proto::wrapper::xlqy3::proto as p;
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let id = builder.create_string("entity/player/持剑者");
    let npc = p::NpcView::create(
        &mut builder,
        &p::NpcViewArgs {
            id: Some(id),
            entity_kind: p::EntityKind::Player,
            cloth_appearance: 2,
            weapon_appearance: 7,
            cloth_class,
            weapon_class,
            ..Default::default()
        },
    );
    let spawned = p::S2cNpcSpawned::create(&mut builder, &p::S2cNpcSpawnedArgs { npc: Some(npc) });
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cNpcSpawned,
            msg: Some(spawned.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

#[test]
fn nearby_player_entity_view_classes_reach_the_paper_doll_extra() {
    // Arrange
    let frame = spawned_player(1, 4);

    // Act
    let decoded = crate::decode::decode_s2c(&frame);

    // Assert
    let crate::decode::S2cKind::NpcChanged(entity) = decoded else {
        panic!("spawn must decode as a typed entity upsert");
    };
    let extra = entity.sprite.expect("remote paper doll").extra;
    assert_eq!(extra, "cloth=2&weapon=7&cloth_class=1&weapon_class=4");
}

#[test]
fn own_inventory_update_derives_classes_from_the_equipped_items() {
    // Arrange
    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.sprite = Some(xlqy_core::Sprite {
        frame_base: "player/warrior-male".into(),
        extra: "cloth=2&weapon=7".into(),
        ..Default::default()
    });
    let update = crate::decode::S2cKind::Inventory {
        patch: None,
        bag: Vec::new(),
        quick_items: Vec::new(),
        equip: vec![item(5, 3), item(7, 4)],
        craft: Vec::new(),
        store: Vec::new(),
        sale: Vec::new(),
        cursor: None,
        gold: 0,
        store_gold: 0,
        item_gold: 0,
        cloth_appearance: 2,
        weapon_appearance: 7,
        cloth_class_override: 0,
        weapon_class_override: 0,
        aura_tint: 0,
    };

    // Act
    crate::decode::apply_s2c_to_world(&mut world, &update);

    // Assert
    let extra = world.char.sprite.map(|sprite| sprite.extra);
    assert_eq!(
        extra.as_deref(),
        Some("cloth=2&weapon=7&cloth_class=3&weapon_class=4")
    );
    assert!(!world.char.body_transformed);
}

#[test]
fn own_inventory_update_tracks_transformed_body_flag() {
    let mut world = xlqy_core::WorldSnapshot::default();
    let inv = |cloth_appearance| crate::decode::S2cKind::Inventory {
        patch: None,
        bag: Vec::new(),
        quick_items: Vec::new(),
        equip: Vec::new(),
        craft: Vec::new(),
        store: Vec::new(),
        sale: Vec::new(),
        cursor: None,
        gold: 0,
        store_gold: 0,
        item_gold: 0,
        cloth_appearance,
        weapon_appearance: 0,
        cloth_class_override: 0,
        weapon_class_override: 0,
        aura_tint: 0,
    };

    crate::decode::apply_s2c_to_world(&mut world, &inv((1 << 8) | 99));
    assert!(world.char.body_transformed);

    // Wedding outfit (high byte 8) does not show the revert-body button.
    crate::decode::apply_s2c_to_world(&mut world, &inv((8 << 8) | 1));
    assert!(!world.char.body_transformed);

    crate::decode::apply_s2c_to_world(&mut world, &inv(7));
    assert!(!world.char.body_transformed);
}

#[test]
fn own_inventory_and_mount_preserve_wardrobe_class_overrides_and_aura_tint() {
    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.sprite = Some(xlqy_core::Sprite {
        extra: "cloth=1&weapon=0".into(),
        ..Default::default()
    });
    let update = crate::decode::S2cKind::Inventory {
        patch: None,
        bag: Vec::new(),
        quick_items: Vec::new(),
        equip: Vec::new(),
        craft: Vec::new(),
        store: Vec::new(),
        sale: Vec::new(),
        cursor: None,
        gold: 0,
        store_gold: 0,
        item_gold: 0,
        cloth_appearance: 9,
        weapon_appearance: 5,
        cloth_class_override: 4,
        weapon_class_override: 5,
        aura_tint: 11,
    };
    crate::decode::apply_s2c_to_world(&mut world, &update);
    assert_eq!(
        world.char.sprite.as_ref().map(|s| s.extra.as_str()),
        Some("cloth=9&weapon=5&cloth_class=4&aura_tint=11")
    );

    // Subsequent MountAppearance preserves the active class overrides & aura_tint.
    let mount = crate::decode::S2cKind::MountAppearance(Some(xlqy_core::Sprite {
        extra: "cloth=9&weapon=5".into(),
        ..Default::default()
    }));
    crate::decode::apply_s2c_to_world(&mut world, &mount);
    assert_eq!(
        world.char.mount_sprite.as_ref().map(|s| s.extra.as_str()),
        Some("cloth=9&weapon=5&cloth_class=4&aura_tint=11")
    );
}
