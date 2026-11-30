use super::*;

#[test]
fn source_food_stats_populate_medicine_choices_with_legacy_use_fields_zero() {
    for (kind, life, thew, mana, expected) in [
        (11, 240, 0, 0, 0),
        (11, 0, 60, 0, 1),
        (11, 0, 0, 60, 2),
        (12, 100, 0, 0, 3),
    ] {
        // Arrange: snapshot.rs encodes source m_Life/m_Thew/m_Mana in stats;
        // all three legacy use_* fields are explicitly zero in production.
        let mut builder = FlatBufferBuilder::new();
        let id = builder.create_string("test/source-food");
        let stats = p::SnapItemStats::create(
            &mut builder,
            &p::SnapItemStatsArgs {
                life,
                thew,
                mana,
                ..Default::default()
            },
        );
        let offset = p::SnapItemDef::create(
            &mut builder,
            &p::SnapItemDefArgs {
                definition_id: Some(id),
                kind: p::ItemKind(kind),
                stats: Some(stats),
                use_life: 0,
                use_thew: 0,
                use_mana: 0,
                ..Default::default()
            },
        );
        builder.finish(offset, None);
        let encoded = flatbuffers::root::<p::SnapItemDef>(builder.finished_data()).unwrap();
        let definition = item_def(encoded);
        let bag = vec![ItemInstance {
            definition_id: "test/source-food".into(),
            name: "原版药品".into(),
            qty: 1,
            ..Default::default()
        }];
        let mut choices = Default::default();
        // Act
        xlqy_core::assistant::medicine::append_item_choices(&mut choices, &[], &bag, &[definition]);
        // Assert
        for (index, names) in choices.iter().enumerate() {
            assert_eq!(
                names,
                &if index == expected {
                    vec!["原版药品".to_string()]
                } else {
                    vec![]
                }
            );
        }
    }
}

#[test]
fn source_cost_decodes_only_when_explicitly_present_in_catalogue() {
    for (known, cost, expected) in [
        (false, 99, None),
        (true, 101, Some(101)),
        (true, 0, Some(0)),
    ] {
        // Arrange
        let mut builder = FlatBufferBuilder::new();
        let offset = p::SnapItemDef::create(
            &mut builder,
            &p::SnapItemDefArgs {
                source_cost: cost,
                source_cost_known: known,
                ..Default::default()
            },
        );
        builder.finish(offset, None);
        let encoded = flatbuffers::root::<p::SnapItemDef>(builder.finished_data()).unwrap();
        // Act
        let item = item_def(encoded);
        // Assert
        assert_eq!(item.source_cost, expected);
    }
}

#[test]
fn detached_sale_result_is_retained_without_fabricating_an_open_shop() {
    // Arrange
    let mut world = WorldSnapshot::default();
    let result = ShopResult {
        ok: false,
        reason: "normal-shop-disabled-outside-city".into(),
        ..Default::default()
    };
    // Act
    let changed = apply_s2c_to_world(&mut world, &S2cKind::ShopResult(result.clone()));
    // Assert
    assert!(changed);
    assert_eq!(world.last_shop_result, Some(result));
    assert!(world.shop.is_none());
}
