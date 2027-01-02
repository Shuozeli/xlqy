//! 挂机设置 forms over the shared assistant config editor.

use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::game::AssistantConfigAction as Edit;
use crate::testing::{assistant_control_result, assistant_with_config};
use crate::GameEvent;

fn edit(client: &mut WebClient, action: Edit) {
    game(client, GameEvent::AssistantConfig(action));
}

fn synced() -> WebClient {
    let mut client = in_world(&[], &[]);
    client.on_message(&assistant_with_config(5));
    drain(&mut client);
    client
}

fn config(client: &WebClient) -> crate::projection::AssistantConfigView {
    crate::projection::project_app(client)
        .play
        .unwrap()
        .assistant
        .config
}

#[test]
fn the_server_config_fills_the_form() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.on_message(&assistant_with_config(5));

    // Assert
    let view = config(&client);
    assert!(view.synchronized && view.editable && !view.dirty);
    assert_eq!(view.activities[0].label, "自动拾取");
    assert!(view.activities[0].on);
    assert!(!view.activities[4].on);
    assert_eq!(view.attack_slots.len(), 6);
    assert_eq!(view.support_slots.len(), 4);
    assert_eq!(view.medicine[0].label, "生命");
}

#[test]
fn saving_an_edit_sends_the_typed_update_on_the_server_revision() {
    // Arrange
    let mut client = synced();
    edit(
        &mut client,
        Edit::Activity {
            kind: 4,
            enabled: true,
        },
    );

    // Act
    edit(&mut client, Edit::Save);
    let frames = drain(&mut client);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frames[0]).unwrap();
    let update = wrapper
        .msg_as_c2s_assistant_update_config()
        .expect("update config");
    assert_eq!(update.expected_config_revision(), 5);
    assert_eq!(update.run_id(), 0);
    let activities = update.config().unwrap().activities().unwrap();
    assert!(activities
        .iter()
        .any(|a| a.kind() == p::AssistantActivityKind::Combat && a.enabled()));
    assert!(config(&client).saving);
}

#[test]
fn a_rejected_save_unlocks_the_form_with_the_reason() {
    // Arrange
    let mut client = synced();
    edit(
        &mut client,
        Edit::Basic {
            key: "auto_repair".into(),
            enabled: true,
        },
    );
    edit(&mut client, Edit::Save);
    drain(&mut client);

    // Act
    client.on_message(&assistant_control_result(1, true, "invalid-config"));

    // Assert
    let view = config(&client);
    assert!(!view.saving && view.dirty);
    assert_eq!(view.feedback, "服务端拒绝了无效配置");
}

#[test]
fn save_before_the_server_config_sends_nothing() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    edit(&mut client, Edit::Save);

    // Assert
    assert!(drain(&mut client).is_empty());
    assert_eq!(config(&client).feedback, "尚未同步服务端配置");
}

#[test]
fn an_unknown_switch_key_is_ignored() {
    // Arrange
    let mut client = synced();

    // Act
    edit(
        &mut client,
        Edit::Basic {
            key: "auto_everything".into(),
            enabled: true,
        },
    );

    // Assert
    assert!(!config(&client).dirty);
}

#[test]
fn skill_slots_and_medicine_rows_edit_the_draft() {
    // Arrange
    let mut client = synced();

    // Act
    edit(
        &mut client,
        Edit::SkillSlot {
            support: false,
            index: 0,
            quick: 2,
        },
    );
    edit(
        &mut client,
        Edit::Medicine {
            row: 0,
            enabled: true,
            threshold: 40,
            interval: 3,
            item: "金创药".into(),
        },
    );

    // Assert
    let view = config(&client);
    assert_eq!(view.attack_slots[0].quick, 2);
    assert!(!view.attack_slots[0].disabled);
    assert_eq!(view.medicine[0].threshold, 40);
    assert_eq!(view.medicine[0].item, "金创药");
    assert!(view.dirty && view.can_save);
}

#[test]
fn revert_restores_the_server_config() {
    // Arrange
    let mut client = synced();
    edit(&mut client, Edit::MedicineMaster(true));

    // Act
    edit(&mut client, Edit::Revert);

    // Assert
    let view = config(&client);
    assert!(!view.dirty && !view.medicine_enabled);
    assert_eq!(view.feedback, "已重新载入服务端配置");
}

#[test]
fn start_waits_for_explicit_save_or_revert_and_never_rewinds_the_revision() {
    let mut client = synced();
    edit(
        &mut client,
        Edit::Activity {
            kind: 4,
            enabled: true,
        },
    );
    game(&mut client, GameEvent::AssistantStart);
    assert!(drain(&mut client).is_empty());
    edit(&mut client, Edit::Save);
    game(&mut client, GameEvent::AssistantStart);
    let out = drain(&mut client);
    assert_eq!(out.len(), 1);
    assert!(flatbuffers::size_prefixed_root::<p::C2sWrapper>(&out[0])
        .unwrap()
        .msg_as_c2s_assistant_update_config()
        .is_some());
    client.on_message(&crate::testing::assistant_config_changed(9));
    client.on_message(&crate::testing::assistant_config_changed(7));
    assert_eq!(client.game.assistant_editor.server_revision, 9);
    assert_eq!(client.game.assistant.as_ref().unwrap().config_revision, 9);
    edit(&mut client, Edit::Revert);
    game(&mut client, GameEvent::AssistantStart);
    let start = drain(&mut client);
    assert_eq!(
        flatbuffers::size_prefixed_root::<p::C2sWrapper>(&start[0])
            .unwrap()
            .msg_as_c2s_assistant_start()
            .unwrap()
            .expected_config_revision(),
        9
    );
}
