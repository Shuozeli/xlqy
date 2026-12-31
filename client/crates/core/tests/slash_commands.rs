//! Status.cpp ParseCommand (`/解散帮派`, `/删除好友`) and SeeGroup.cpp 加入/邀请.
use xlqy_core::{
    dispatch_with_world, reduce, ChatChannel, Modal, ModalOwner, PlayerMenu, PlayerMenuAction,
    PlayerMenuSource, ServerAction, UiEvent, UiModel, WorldSnapshot,
};

fn world_model() -> UiModel {
    let mut model = UiModel::default();
    model.chat_channel = ChatChannel::World;
    model
}

#[test]
fn dissolve_guild_command_opens_the_reason_box_instead_of_chatting() {
    // Arrange
    let mut model = world_model();

    // Act
    let emitted = reduce(&mut model, UiEvent::ChatSubmit("/解散帮派".into()));

    // Assert
    assert!(emitted.is_empty());
    assert!(matches!(
        &model.modal,
        Some(Modal::Input { owner: ModalOwner::Guild, prompt, verb, .. })
            if prompt == "输入解散原因：" && verb == "guild-dissolve"
    ));
    assert!(model.chat_draft.is_empty());
}

#[test]
fn dissolve_reason_confirms_into_the_guild_dissolve_command() {
    // Arrange
    let mut model = world_model();
    reduce(&mut model, UiEvent::ChatSubmit("/解散帮派".into()));

    // Act
    let emitted = reduce(&mut model, UiEvent::ModalInput("重整山门".into()));

    // Assert
    assert!(matches!(
        emitted.as_slice(),
        [ServerAction::Act { verb, arg, .. }] if verb == "guild-dissolve" && arg == "重整山门"
    ));
}

#[test]
fn delete_friend_command_deletes_the_chat_target_instead_of_chatting() {
    // Arrange
    let mut model = world_model();
    model.chat_target = "旧友".into();

    // Act
    let emitted = reduce(&mut model, UiEvent::ChatSubmit("/删除好友".into()));

    // Assert
    assert!(matches!(
        emitted.as_slice(),
        [ServerAction::Act { verb, arg, .. }] if verb == "frienddel" && arg == "旧友"
    ));
}

#[test]
fn delete_friend_command_without_a_target_sends_nothing() {
    // Arrange
    let mut model = world_model();

    // Act
    let emitted = reduce(&mut model, UiEvent::ChatSubmit("/删除好友".into()));

    // Assert
    assert!(emitted.is_empty());
}

#[test]
fn see_group_buttons_address_the_inspected_player() {
    // Arrange: PopMenu 帮派 on 帮主乙 remembers the player for SeeGroup.
    let (mut model, mut world) = (UiModel::default(), WorldSnapshot::default());
    reduce(
        &mut model,
        UiEvent::PlayerMenuOpened(PlayerMenu {
            source: PlayerMenuSource::World {
                nearby_index: None,
            },
            name: "帮主乙".into(),
            anchor: [0, 0],
        }),
    );
    dispatch_with_world(
        &mut model,
        UiEvent::PlayerMenuAction(PlayerMenuAction::Guild),
        &mut world,
    );

    // Act
    let apply = reduce(&mut model, UiEvent::SeeGroupAction { invite: false });
    let invite = reduce(&mut model, UiEvent::SeeGroupAction { invite: true });

    // Assert
    assert!(matches!(
        apply.as_slice(),
        [ServerAction::Act { verb, arg, .. }] if verb == "guild-apply" && arg == "帮主乙"
    ));
    assert!(matches!(
        invite.as_slice(),
        [ServerAction::Act { verb, arg, .. }] if verb == "guild-invite" && arg == "帮主乙"
    ));
}
