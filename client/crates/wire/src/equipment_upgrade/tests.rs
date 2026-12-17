use crate::{
    apply_s2c_to_world, decode_s2c, encode_client_command, proto::wrapper::xlqy3::proto as p,
    S2cKind,
};
use xlqy_app::ClientCommand;
use xlqy_core::equipment_upgrade::{
    EquipmentUpgradeReject, EquipmentUpgradeReply, EquipmentUpgradeRequest, EquipmentUpgradeStat,
};
use xlqy_core::WorldSnapshot;

fn item<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    name: &str,
    tier: u8,
) -> flatbuffers::WIPOffset<p::EquipmentUpgradeItem<'a>> {
    let template_id = b.create_string(&format!("item/{name}"));
    let name = b.create_string(name);
    let line_id = b.create_string("weapon/释/男/main");
    p::EquipmentUpgradeItem::create(
        b,
        &p::EquipmentUpgradeItemArgs {
            template_id: Some(template_id),
            name: Some(name),
            line_id: Some(line_id),
            tier,
            item_class: 3,
        },
    )
}

fn finish(
    mut b: flatbuffers::FlatBufferBuilder<'_>,
    msg_type: p::AnyS2c,
    msg: flatbuffers::WIPOffset<flatbuffers::UnionWIPOffset>,
) -> Vec<u8> {
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type,
            msg: Some(msg),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

fn preview_frame(reject: p::EquipmentUpgradeReject, stat: p::EquipmentUpgradeStat) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let current = item(&mut b, "霜冥刃", 60);
    let target = item(&mut b, "古锭刀", 70);
    let message = b.create_string("");
    let gem = b.create_string("完美升级宝石");
    let change = p::EquipmentUpgradeStatChange::create(
        &mut b,
        &p::EquipmentUpgradeStatChangeArgs {
            stat,
            before: 118,
            after: 294,
        },
    );
    let stats = b.create_vector(&[change]);
    let preview = p::S2cEquipmentUpgradePreview::create(
        &mut b,
        &p::S2cEquipmentUpgradePreviewArgs {
            reject,
            message: Some(message),
            current: Some(current),
            target: Some(target),
            gem: Some(gem),
            gem_count: 5,
            gem_available: 6,
            stats: Some(stats),
            gold_cost: 1_200,
            gold_available: 5_000,
            numen_cost: 30,
            numen_available: 100,
            mode: p::EquipmentUpgradeMode::Upgrade,
            ..Default::default()
        },
    );
    finish(
        b,
        p::AnyS2c::S2cEquipmentUpgradePreview,
        preview.as_union_value(),
    )
}

fn result_frame(reject: p::EquipmentUpgradeReject) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let upgraded = item(&mut b, "古锭刀", 70);
    let message = b.create_string("");
    let gem = b.create_string("完美升级宝石");
    let result = p::S2cEquipmentUpgradeResult::create(
        &mut b,
        &p::S2cEquipmentUpgradeResultArgs {
            ok: reject == p::EquipmentUpgradeReject::EquipmentUpgradeRejectNone,
            reject,
            message: Some(message),
            item: Some(upgraded),
            gem: Some(gem),
            gem_count: 5,
            gold_spent: 1_200,
            numen_spent: 30,
            mode: p::EquipmentUpgradeMode::ForgeArtifact,
        },
    );
    finish(
        b,
        p::AnyS2c::S2cEquipmentUpgradeResult,
        result.as_union_value(),
    )
}

fn decoded_preview(frame: &[u8]) -> xlqy_core::equipment_upgrade::EquipmentUpgradePreview {
    match decode_s2c(frame) {
        S2cKind::EquipmentUpgrade(EquipmentUpgradeReply::Preview(preview)) => preview,
        _ => panic!("unexpected equipment upgrade frame"),
    }
}

#[test]
fn preview_frame_decodes_items_gem_and_stats() {
    // Arrange
    let frame = preview_frame(
        p::EquipmentUpgradeReject::EquipmentUpgradeRejectNone,
        p::EquipmentUpgradeStat::PhysicalAttack,
    );

    // Act
    let preview = decoded_preview(&frame);

    // Assert
    assert_eq!(preview.reject, EquipmentUpgradeReject::None);
    assert_eq!(preview.current.expect("current").name, "霜冥刃");
    let target = preview.target.expect("target");
    assert_eq!(
        (target.template_id.as_str(), target.tier),
        ("item/古锭刀", 70)
    );
    assert_eq!(target.line_id, "weapon/释/男/main");
    assert_eq!(
        (
            preview.gem.as_str(),
            preview.gem_count,
            preview.gem_available
        ),
        ("完美升级宝石", 5, 6)
    );
    assert_eq!(preview.stats[0].stat, EquipmentUpgradeStat::PhysicalAttack);
    assert_eq!((preview.gold_cost, preview.gold_available), (1_200, 5_000));
    assert_eq!((preview.numen_cost, preview.numen_available), (30, 100));
    assert_eq!(
        (preview.stats[0].before, preview.stats[0].after),
        (118, 294)
    );
}

#[test]
fn every_wire_reject_maps_to_its_typed_reason() {
    // Arrange
    let cases = [
        (
            p::EquipmentUpgradeReject::NotOpen,
            EquipmentUpgradeReject::NotOpen,
        ),
        (
            p::EquipmentUpgradeReject::WrongClass,
            EquipmentUpgradeReject::WrongClass,
        ),
        (
            p::EquipmentUpgradeReject::CraftSlotCount,
            EquipmentUpgradeReject::CraftSlotCount,
        ),
        (
            p::EquipmentUpgradeReject::NotUpgradable,
            EquipmentUpgradeReject::NotUpgradable,
        ),
        (
            p::EquipmentUpgradeReject::GemShort,
            EquipmentUpgradeReject::GemShort,
        ),
        (
            p::EquipmentUpgradeReject::Stale,
            EquipmentUpgradeReject::Stale,
        ),
        (
            p::EquipmentUpgradeReject::GoldShort,
            EquipmentUpgradeReject::GoldShort,
        ),
        (
            p::EquipmentUpgradeReject::NumenShort,
            EquipmentUpgradeReject::NumenShort,
        ),
        (
            p::EquipmentUpgradeReject::MaterialShort,
            EquipmentUpgradeReject::MaterialShort,
        ),
    ];

    // Act
    let decoded: Vec<_> = cases
        .iter()
        .map(|(wire, _)| {
            decoded_preview(&preview_frame(*wire, p::EquipmentUpgradeStat::Life)).reject
        })
        .collect();

    // Assert
    let expected: Vec<_> = cases.iter().map(|(_, typed)| *typed).collect();
    assert_eq!(decoded, expected);
}

#[test]
fn every_wire_stat_maps_to_its_typed_stat() {
    // Arrange
    let stats = [
        p::EquipmentUpgradeStat::PhysicalAttack,
        p::EquipmentUpgradeStat::MagicAttack,
        p::EquipmentUpgradeStat::PhysicalDefense,
        p::EquipmentUpgradeStat::MagicDefense,
        p::EquipmentUpgradeStat::Accuracy,
        p::EquipmentUpgradeStat::Dodge,
        p::EquipmentUpgradeStat::Life,
        p::EquipmentUpgradeStat::Thew,
        p::EquipmentUpgradeStat::Mana,
        p::EquipmentUpgradeStat::Durability,
        p::EquipmentUpgradeStat::RequiredLevel,
    ];
    let none = p::EquipmentUpgradeReject::EquipmentUpgradeRejectNone;

    // Act
    let labels: Vec<_> = stats
        .iter()
        .map(|stat| {
            decoded_preview(&preview_frame(none, *stat)).stats[0]
                .stat
                .label()
        })
        .collect();

    // Assert
    assert_eq!(
        labels,
        [
            "物攻",
            "法攻",
            "物防",
            "法防",
            "命中",
            "躲避",
            "生命",
            "体力",
            "法力",
            "耐久",
            "需求等级"
        ]
    );
}

#[test]
fn unknown_reject_fails_closed() {
    // Arrange
    let frame = preview_frame(
        p::EquipmentUpgradeReject(200),
        p::EquipmentUpgradeStat::Life,
    );

    // Act
    let decoded = decode_s2c(&frame);

    // Assert
    assert!(matches!(decoded, S2cKind::Invalid(_)));
}

#[test]
fn unspecified_stat_fails_closed() {
    // Arrange
    let frame = preview_frame(
        p::EquipmentUpgradeReject::EquipmentUpgradeRejectNone,
        p::EquipmentUpgradeStat::EquipmentUpgradeStatUnspecified,
    );

    // Act
    let decoded = decode_s2c(&frame);

    // Assert
    assert!(matches!(decoded, S2cKind::Invalid(_)));
}

#[test]
fn unknown_reject_in_a_result_fails_closed() {
    // Arrange
    let frame = result_frame(p::EquipmentUpgradeReject(99));

    // Act
    let decoded = decode_s2c(&frame);

    // Assert
    assert!(matches!(decoded, S2cKind::Invalid(_)));
}

#[test]
fn result_frame_decodes_the_upgraded_item() {
    // Arrange
    let frame = result_frame(p::EquipmentUpgradeReject::EquipmentUpgradeRejectNone);

    // Act
    let decoded = decode_s2c(&frame);

    // Assert
    let S2cKind::EquipmentUpgrade(EquipmentUpgradeReply::Result(result)) = decoded else {
        panic!("unexpected equipment upgrade frame");
    };
    assert!(result.ok);
    assert_eq!(result.item.expect("item").name, "古锭刀");
    assert_eq!((result.gem.as_str(), result.gem_count), ("完美升级宝石", 5));
    assert_eq!((result.gold_spent, result.numen_spent), (1_200, 30));
}

#[test]
fn preview_opens_the_world_window_and_survives_a_world_snapshot() {
    // Arrange
    let mut world = WorldSnapshot::default();
    let preview = decode_s2c(&preview_frame(
        p::EquipmentUpgradeReject::EquipmentUpgradeRejectNone,
        p::EquipmentUpgradeStat::Life,
    ));
    apply_s2c_to_world(&mut world, &preview);

    // Act
    apply_s2c_to_world(&mut world, &S2cKind::World(Box::default()));

    // Assert
    assert!(world.equipment_upgrade.open);
    assert!(world.equipment_upgrade.preview.is_some());
}

#[test]
fn inventory_frame_while_open_requests_a_refresh() {
    // Arrange
    let mut world = WorldSnapshot::default();
    let preview = decode_s2c(&preview_frame(
        p::EquipmentUpgradeReject::EquipmentUpgradeRejectNone,
        p::EquipmentUpgradeStat::Life,
    ));
    apply_s2c_to_world(&mut world, &preview);
    let inventory = S2cKind::Inventory {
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
        cloth_appearance: 0,
        weapon_appearance: 0,
    };

    // Act
    apply_s2c_to_world(&mut world, &inventory);

    // Assert
    assert_eq!(
        world.equipment_upgrade.take_refresh(),
        Some(EquipmentUpgradeRequest::Preview {
            mode: xlqy_core::equipment_upgrade::EquipmentUpgradeMode::Upgrade
        })
    );
}

#[test]
fn every_request_encodes_its_wire_action() {
    // Arrange
    let requests = [
        (
            EquipmentUpgradeRequest::Preview {
                mode: xlqy_core::equipment_upgrade::EquipmentUpgradeMode::ForgeArtifact,
            },
            p::EquipmentUpgradeAction::Preview,
            "",
        ),
        (
            EquipmentUpgradeRequest::Confirm {
                target_template_id: "item/古锭刀".into(),
                mode: xlqy_core::equipment_upgrade::EquipmentUpgradeMode::Upgrade,
            },
            p::EquipmentUpgradeAction::Confirm,
            "item/古锭刀",
        ),
        (
            EquipmentUpgradeRequest::Close,
            p::EquipmentUpgradeAction::Close,
            "",
        ),
    ];

    // Act
    let encoded: Vec<_> = requests
        .iter()
        .map(|(request, ..)| {
            encode_client_command(&ClientCommand::EquipmentUpgrade(request.clone()))
        })
        .collect();

    // Assert
    for (bytes, (_, action, target)) in encoded.iter().zip(&requests) {
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(bytes).unwrap();
        assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sEquipmentUpgrade);
        let message = wrapper.msg_as_c2s_equipment_upgrade().unwrap();
        assert_eq!(message.action(), *action);
        assert_eq!(message.target_template_id(), Some(*target));
    }
}

#[test]
fn a_mount_preview_decodes_its_second_material() {
    // Arrange
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let current = item(&mut b, "灵风", 60);
    let material = b.create_string("坐骑灵羽");
    let preview = p::S2cEquipmentUpgradePreview::create(
        &mut b,
        &p::S2cEquipmentUpgradePreviewArgs {
            current: Some(current),
            material: Some(material),
            material_count: 20,
            material_available: 7,
            ..Default::default()
        },
    );
    let frame = finish(
        b,
        p::AnyS2c::S2cEquipmentUpgradePreview,
        preview.as_union_value(),
    );

    // Act
    let preview = decoded_preview(&frame);

    // Assert
    assert_eq!(
        (
            preview.material.as_str(),
            preview.material_count,
            preview.material_available
        ),
        ("坐骑灵羽", 20, 7)
    );
}

fn frame_with_enhance_table(success_percent: u8, numen_divisor: i32) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let rows = b.create_vector(&[p::EnhanceRow::new(100, 10, 1, success_percent, 0)]);
    let enhance = p::EnhanceTable::create(
        &mut b,
        &p::EnhanceTableArgs {
            rows: Some(rows),
            numen_divisor,
            no_setback_star: 7,
            sure_below_star: 10,
            sure_available: true,
        },
    );
    let preview = p::S2cEquipmentUpgradePreview::create(
        &mut b,
        &p::S2cEquipmentUpgradePreviewArgs {
            enhance: Some(enhance),
            ..Default::default()
        },
    );
    finish(
        b,
        p::AnyS2c::S2cEquipmentUpgradePreview,
        preview.as_union_value(),
    )
}

#[test]
fn a_preview_decodes_the_enhancement_table() {
    // Arrange
    let frame = frame_with_enhance_table(90, 8);

    // Act
    let table = decoded_preview(&frame).enhance.expect("table");

    // Assert
    assert_eq!(table.rows.len(), 1);
    assert_eq!((table.rows[0].gold_factor, table.rows[0].gems), (100, 1));
    assert_eq!((table.rows[0].numen_factor, table.numen_divisor), (10, 8));
    assert_eq!((table.no_setback_star, table.sure_below_star), (7, 10));
    assert!(table.sure_available);
}

#[test]
fn a_malformed_enhancement_table_fails_closed() {
    // Arrange
    let frames = [
        frame_with_enhance_table(90, 0),
        frame_with_enhance_table(101, 8),
    ];

    // Act
    let decoded = frames.map(|frame| matches!(decode_s2c(&frame), S2cKind::Invalid(_)));

    // Assert
    assert_eq!(decoded, [true, true]);
}

#[test]
fn a_preview_of_a_server_without_the_table_still_decodes() {
    // Arrange: `preview_frame` writes what 0.8.41's server writes.
    let frame = preview_frame(
        p::EquipmentUpgradeReject::EquipmentUpgradeRejectNone,
        p::EquipmentUpgradeStat::PhysicalAttack,
    );

    // Act
    let preview = decoded_preview(&frame);

    // Assert
    assert_eq!(preview.enhance, None);
    assert_eq!(preview.current.expect("current").name, "霜冥刃");
}
