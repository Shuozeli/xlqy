//! Equipment windows of the touch panels: each button sends the shared
//! typed command, applies the graphical client's optimistic local half, and
//! the scene projection reads the server's window state from the world.

use xlqy_app::ClientCommand;
use xlqy_core::equipment_inlay::EquipmentInlayRequest;
use xlqy_core::equipment_progression::InlayStat;
use xlqy_core::equipment_recycle::{EquipmentRecycleRequest, EquipmentRecycleUiEvent};
use xlqy_core::equipment_refine::{EquipmentRefineRequest, EquipmentRefineUiEvent};
use xlqy_core::equipment_upgrade::{
    EquipmentUpgradeItem, EquipmentUpgradeMode, EquipmentUpgradePreview, EquipmentUpgradeReply,
    EquipmentUpgradeRequest,
};
use xlqy_wire::S2cKind;

use super::*;
use crate::game::EquipmentAction;
use crate::projection::project_scene;

fn upgrade_item(name: &str, tier: u8) -> EquipmentUpgradeItem {
    EquipmentUpgradeItem {
        template_id: format!("item/{name}"),
        name: name.into(),
        tier,
        item_class: 3,
        ..EquipmentUpgradeItem::default()
    }
}

/// The server's 欧冶子 preview: an upgradable 古锭刀, plus 坐骑灵羽 when
/// `material` names one (a mount upgrade).
fn upgrade_preview(material: &str) -> S2cKind {
    S2cKind::EquipmentUpgrade(EquipmentUpgradeReply::Preview(EquipmentUpgradePreview {
        current: Some(upgrade_item("霜冥刃", 60)),
        target: Some(upgrade_item("古锭刀", 70)),
        gem: "完美升级宝石".into(),
        gem_count: 5,
        gem_available: 6,
        gold_cost: 1_200,
        gold_available: 5_000,
        numen_cost: 30,
        numen_available: 100,
        material: material.into(),
        material_count: 20,
        material_available: 7,
        ..EquipmentUpgradePreview::default()
    }))
}

/// An authoritative inventory frame (bag, 合成栏, gold, …).
fn inventory_frame() -> S2cKind {
    S2cKind::Inventory {
        patch: None,
        bag: Vec::new(),
        quick_items: Vec::new(),
        equip: Vec::new(),
        craft: Vec::new(),
        store: Vec::new(),
        sale: Vec::new(),
        cursor: None,
        gold: 5_000,
        store_gold: 0,
        item_gold: 0,
        cloth_appearance: 0,
        weapon_appearance: 0,
        cloth_class_override: 0,
        weapon_class_override: 0,
        aura_tint: 0,
    }
}

fn upgrade_preview_request(mode: EquipmentUpgradeMode) -> Vec<u8> {
    command(ClientCommand::EquipmentUpgrade(
        EquipmentUpgradeRequest::Preview { mode },
    ))
}

fn recycle_state(class_mask: u8, preview_items: u16, gold: u64) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let message = b.create_string("");
    let body = p::S2cEquipmentRecycleState::create(
        &mut b,
        &p::S2cEquipmentRecycleStateArgs {
            class_mask,
            count_class1: 2,
            count_class2: 1,
            preview_items,
            preview_gold: gold,
            enhance_cap: 5,
            message: Some(message),
            ..Default::default()
        },
    );
    crate::testing::finish(
        b,
        p::AnyS2c::S2cEquipmentRecycleState,
        body.as_union_value(),
    )
}

fn command(command: ClientCommand) -> Vec<u8> {
    xlqy_wire::encode_client_command(&command)
}

#[test]
fn recycle_open_sends_the_preview_and_opens_the_window() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.equipment_action(EquipmentAction::Recycle(EquipmentRecycleUiEvent::Open));

    // Assert
    assert_eq!(
        drain(&mut client),
        [command(ClientCommand::EquipmentRecycle(
            EquipmentRecycleUiEvent::Open.request()
        ))]
    );
    assert!(project_scene(&client).unwrap().recycle.open);
}

#[test]
fn the_recycle_view_shows_the_server_snapshot() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.equipment_action(EquipmentAction::Recycle(EquipmentRecycleUiEvent::Open));
    drain(&mut client);

    // Act
    client.on_message(&recycle_state(0b0011, 3, 1_200));

    // Assert
    let recycle = project_scene(&client).unwrap().recycle;
    assert_eq!(
        (
            recycle.open,
            recycle.class_mask,
            recycle.preview_items,
            recycle.preview_gold_text.as_str()
        ),
        (true, 0b0011, 3, "1200")
    );
    assert_eq!(
        (
            recycle.count_class1,
            recycle.count_class2,
            recycle.enhance_cap
        ),
        (2, 1, 5)
    );
}

#[test]
fn recycle_close_sends_close_and_closes_the_window() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.equipment_action(EquipmentAction::Recycle(EquipmentRecycleUiEvent::Open));
    client.on_message(&recycle_state(0b0011, 3, 1_200));
    drain(&mut client);

    // Act
    client.equipment_action(EquipmentAction::Recycle(EquipmentRecycleUiEvent::Close));

    // Assert
    assert_eq!(
        drain(&mut client),
        [command(ClientCommand::EquipmentRecycle(
            EquipmentRecycleRequest::Close
        ))]
    );
    assert!(!project_scene(&client).unwrap().recycle.open);
}

#[test]
fn inlay_and_refine_buttons_send_their_typed_requests() {
    // Arrange
    let mut client = in_world(&[], &[]);
    let stat = InlayStat::from_wire(1).expect("a stat with wire code 1");

    // Act
    client.equipment_action(EquipmentAction::inlay_stat(1).unwrap());
    client.equipment_action(EquipmentAction::Refine(EquipmentRefineUiEvent::Roll(0b10)));

    // Assert
    assert_eq!(
        drain(&mut client),
        [
            command(ClientCommand::EquipmentInlay(
                EquipmentInlayRequest::Inlay { stat }
            )),
            command(ClientCommand::EquipmentRefine(
                EquipmentRefineUiEvent::Roll(0b10).request()
            )),
        ]
    );
    assert!(matches!(
        EquipmentRefineUiEvent::Roll(0b10).request(),
        EquipmentRefineRequest::Roll { .. }
    ));
}

#[test]
fn an_unknown_inlay_stat_is_not_an_action() {
    // Arrange
    let unknown = u8::MAX;

    // Act
    let action = EquipmentAction::inlay_stat(unknown);

    // Assert
    assert_eq!(action, None);
}

#[test]
fn craft_moves_use_the_shared_bag_and_life_skill_containers() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.equipment_action(EquipmentAction::BagToCraft {
        bag_slot: 4,
        craft_slot: 0,
    });
    client.equipment_action(EquipmentAction::CraftToBag {
        craft_slot: 0,
        bag_slot: 9,
    });

    // Assert
    assert_eq!(
        drain(&mut client),
        [
            command(ClientCommand::MoveItem {
                from_container: 1,
                from: 4,
                to_container: 4,
                to: 0,
            }),
            command(ClientCommand::MoveItem {
                from_container: 4,
                from: 0,
                to_container: 1,
                to: 9,
            }),
        ]
    );
}

#[test]
fn upgrade_confirm_without_a_preview_is_refused_locally() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.equipment_action(EquipmentAction::UpgradeConfirm);

    // Assert
    assert!(drain(&mut client).is_empty());
    assert_eq!(notices(&client), ["请先放入装备或坐骑"]);
}

#[test]
fn an_inventory_change_refreshes_the_open_upgrade_preview() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.receive_frame(upgrade_preview(""));
    drain(&mut client);

    // Act
    client.receive_frame(inventory_frame());

    // Assert
    assert_eq!(
        drain(&mut client),
        [upgrade_preview_request(EquipmentUpgradeMode::Upgrade)]
    );
}

#[test]
fn an_inventory_change_without_an_open_window_sends_nothing() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.receive_frame(inventory_frame());

    // Assert
    assert!(drain(&mut client).is_empty());
}

#[test]
fn the_upgrade_view_lists_the_desktop_cost_lines() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.receive_frame(upgrade_preview("坐骑灵羽"));

    // Assert
    let upgrade = project_scene(&client).unwrap().upgrade;
    assert_eq!(
        upgrade.cost_lines,
        [
            "升级宝石：完美升级宝石×5（现有6个）",
            "坐骑材料：坐骑灵羽×20（现有7个）",
            "金钱：1200（现有5000）",
            "元神：30（现有100）",
        ]
    );
    assert!(upgrade.confirm_enabled && !upgrade.mode_is_forge);
    assert_eq!(upgrade.switch_label, "锻造神器");
}

#[test]
fn the_upgrade_switch_asks_for_the_forge_preview() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.receive_frame(upgrade_preview(""));
    drain(&mut client);

    // Act
    client.equipment_action(EquipmentAction::UpgradeSwitchMode);

    // Assert
    assert_eq!(
        drain(&mut client),
        [upgrade_preview_request(EquipmentUpgradeMode::ForgeArtifact)]
    );
    let upgrade = project_scene(&client).unwrap().upgrade;
    assert!(upgrade.mode_is_forge);
    assert_eq!(
        (upgrade.mode_title.as_str(), upgrade.switch_label.as_str()),
        ("锻造神器", "装备升级")
    );
}

#[test]
fn the_upgrade_switch_without_an_open_window_sends_nothing() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.equipment_action(EquipmentAction::UpgradeSwitchMode);

    // Assert
    assert!(drain(&mut client).is_empty());
}
