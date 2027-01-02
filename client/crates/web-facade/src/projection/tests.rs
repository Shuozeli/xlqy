use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::testing::{friend_list, login_ok, world_snapshot, SnapItemSpec};
use crate::{WebClient, WebUiEvent};

const SWORD_ICON: &str = "item-visual/0123456789abcdef";

fn client_in_world(equip: &[SnapItemSpec], bag: &[SnapItemSpec]) -> WebClient {
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    client.on_open();
    client.on_message(&login_ok(&["网页角色"]));
    client.dispatch(WebUiEvent::EnterGame);
    client.on_message(&world_snapshot("网页角色", p::ClientKind::Web, equip, bag));
    client
}

#[test]
fn login_screen_projects_the_remembered_account() {
    // Arrange
    let client = WebClient::new(Some("remembered".into()));

    // Act
    let view = project_app(&client);

    // Assert
    assert_eq!(view.screen, ScreenView::Login);
    assert_eq!(view.account, "remembered");
    assert!(view.remember_account);
    assert!(view.sheet.is_none());
}

#[test]
fn character_select_lists_name_level_archetype_and_map() {
    // Arrange
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    client.on_message(&login_ok(&["网页角色"]));

    // Act
    let view = project_app(&client);

    // Assert
    assert_eq!(view.screen, ScreenView::CharacterSelect);
    assert_eq!(
        view.characters,
        vec![CharacterRowView {
            name: "网页角色".into(),
            level: 30,
            archetype: "道士女".into(),
            map: "杭州城".into(),
        }]
    );
}

#[test]
fn in_world_sheet_shows_the_web_indicator_and_attributes() {
    // Arrange
    let client = client_in_world(&[], &[]);

    // Act
    let sheet = project_app(&client).sheet.expect("sheet");

    // Assert
    assert_eq!(sheet.presence, "网页端在线");
    assert_eq!((sheet.name.as_str(), sheet.level), ("网页角色", 30));
    let stat = |label: &str| {
        sheet
            .attributes
            .iter()
            .find(|row| row.label == label)
            .map(|row| row.value.clone())
    };
    assert_eq!(stat("生命").as_deref(), Some("80/100"));
    assert_eq!(stat("力量").as_deref(), Some("12"));
    assert_eq!(stat("金钱").as_deref(), Some("5000"));
}

#[test]
fn equipment_and_bag_rows_carry_slot_names_and_public_icon_ids() {
    // Arrange
    let equip = [SnapItemSpec {
        slot: 7,
        name: "玄铁剑",
        icon: SWORD_ICON,
        qty: 1,
    }];
    let bag = [SnapItemSpec {
        slot: 2,
        name: "馒头",
        icon: "item-visual/not-a-content-id",
        qty: 3,
    }];
    let client = client_in_world(&equip, &bag);

    // Act
    let sheet = project_app(&client).sheet.expect("sheet");

    // Assert
    assert_eq!(sheet.equipment.len(), 1);
    assert_eq!(sheet.equipment[0].slot_label, "武器");
    assert_eq!(sheet.equipment[0].icon_id, "0123456789abcdef");
    assert_eq!(sheet.bag[0].slot_label, "第3格");
    assert_eq!(sheet.bag[0].quantity, 3);
    assert_eq!(
        sheet.bag[0].icon_id, "",
        "only content ids are public icons"
    );
}

#[test]
fn vault_equipment_count_is_unknown_until_synced_and_does_not_fill_ordinary_slots() {
    let mut client = client_in_world(&[], &[]);
    let sheet = |client: &crate::client::WebClient| project_app(client).sheet.expect("sheet");
    assert_eq!(sheet(&client).vault_equipment_count, None);

    client.game.v3 = Some(xlqy_core::v3_ui::V3LiveState::default());
    assert_eq!(sheet(&client).vault_equipment_count, Some(0));
    client.game.v3.as_mut().unwrap().equips.push(xlqy_core::v3_ui::UiEquipEntry {
        item_uid: 1,
        name: "玄铁剑".into(),
        ..Default::default()
    });
    let shown = sheet(&client);
    assert_eq!(shown.vault_equipment_count, Some(1));
    assert!(shown.bag.is_empty());
}

#[test]
fn friends_show_which_client_they_are_online_with() {
    // Arrange
    let mut client = client_in_world(&[], &[]);
    client.on_message(&friend_list(&[
        ("网页好友", true, p::ClientKind::Web),
        ("桌面好友", true, p::ClientKind::Desktop),
        ("离线好友", false, p::ClientKind::Unspecified),
    ]));

    // Act
    let sheet = project_app(&client).sheet.expect("sheet");

    // Assert
    let presence: Vec<_> = sheet
        .friends
        .iter()
        .map(|friend| (friend.name.as_str(), friend.presence.as_str()))
        .collect();
    assert_eq!(
        presence,
        vec![
            ("网页好友", "网页端在线"),
            ("桌面好友", "客户端在线"),
            ("离线好友", "离线"),
        ]
    );
}
