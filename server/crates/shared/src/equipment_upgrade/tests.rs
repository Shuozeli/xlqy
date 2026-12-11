use super::*;
use crate::encode::{decode_c2s, decode_s2c, encode_c2s, encode_s2c};
use crate::models::{C2sMsg, S2cMsg};
use crate::proto::wrapper::xlqy3::proto as p;

fn item(name: &str, tier: u8) -> EquipmentUpgradeItem {
    EquipmentUpgradeItem {
        template_id: format!("item/{name}"),
        name: name.into(),
        line_id: "weapon/释/男/main".into(),
        tier,
        item_class: 3,
    }
}

#[test]
fn confirm_command_round_trips_with_its_expected_target() {
    // Arrange
    let msg = C2sMsg::EquipmentUpgrade {
        action: EquipmentUpgradeAction::Confirm,
        target_template_id: "item/7065fce5208f3419".into(),
        mode: EquipmentUpgradeMode::ForgeArtifact,
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&msg)).expect("decode");

    // Assert
    assert!(matches!(
        decoded,
        C2sMsg::EquipmentUpgrade { action: EquipmentUpgradeAction::Confirm, ref target_template_id, mode: EquipmentUpgradeMode::ForgeArtifact }
            if target_template_id == "item/7065fce5208f3419"
    ));
}

#[test]
fn unspecified_action_fails_closed() {
    // Arrange
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let m = p::C2sEquipmentUpgrade::create(
        &mut b,
        &p::C2sEquipmentUpgradeArgs {
            action: p::EquipmentUpgradeAction::EquipmentUpgradeActionUnspecified,
            target_template_id: None,
            ..Default::default()
        },
    );
    let w = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sEquipmentUpgrade,
            msg: Some(m.as_union_value()),
        },
    );
    b.finish_size_prefixed(w, None);

    // Act
    let decoded = decode_c2s(b.finished_data());

    // Assert
    assert!(decoded.is_err());
}

#[test]
fn preview_round_trips_items_gem_and_stat_comparison() {
    // Arrange
    let preview = EquipmentUpgradePreview {
        reject: EquipmentUpgradeReject::GemShort,
        message: "完美升级宝石不足5个".into(),
        current: Some(item("霜冥刃", 60)),
        target: Some(item("古锭刀", 70)),
        gem: "完美升级宝石".into(),
        gem_count: 5,
        gem_available: 4,
        stats: vec![EquipmentUpgradeStatChange {
            stat: EquipmentUpgradeStat::PhysicalAttack,
            before: 118,
            after: 294,
        }],
        gold_cost: 1_234_567,
        gold_available: 2_000_000,
        numen_cost: 4_321,
        numen_available: 100,
        mode: EquipmentUpgradeMode::ForgeArtifact,
        ..EquipmentUpgradePreview::default()
    };

    // Act
    let decoded = decode_s2c(&encode_s2c(&S2cMsg::EquipmentUpgradePreview(
        preview.clone(),
    )));

    // Assert
    assert!(matches!(decoded, Ok(S2cMsg::EquipmentUpgradePreview(ref got)) if *got == preview));
}

#[test]
fn result_round_trips_without_an_item() {
    // Arrange
    let result = EquipmentUpgradeResult {
        ok: false,
        reject: EquipmentUpgradeReject::NotUpgradable,
        message: "该装备无法升级".into(),
        item: None,
        gem: String::new(),
        gem_count: 0,
        gold_spent: 0,
        numen_spent: 0,
        mode: EquipmentUpgradeMode::Upgrade,
    };

    // Act
    let decoded = decode_s2c(&encode_s2c(&S2cMsg::EquipmentUpgradeResult(result.clone())));

    // Assert
    assert!(matches!(decoded, Ok(S2cMsg::EquipmentUpgradeResult(ref got)) if *got == result));
}

#[test]
fn preview_round_trips_the_mount_material() {
    // Arrange
    let preview = EquipmentUpgradePreview {
        reject: EquipmentUpgradeReject::MaterialShort,
        message: "坐骑灵羽不足20个".into(),
        current: Some(item("灵风", 60)),
        target: Some(item("锦簇", 70)),
        gem: "无瑕升级宝石".into(),
        gem_count: 5,
        gem_available: 5,
        material: "坐骑灵羽".into(),
        material_count: 20,
        material_available: 7,
        ..EquipmentUpgradePreview::default()
    };

    // Act
    let decoded = decode_s2c(&encode_s2c(&S2cMsg::EquipmentUpgradePreview(
        preview.clone(),
    )));

    // Assert
    assert!(matches!(decoded, Ok(S2cMsg::EquipmentUpgradePreview(ref got)) if *got == preview));
}
