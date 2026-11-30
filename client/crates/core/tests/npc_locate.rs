//! Menu.cpp 查询NPC坐标 prompt and minimap auto-move.
use xlqy_core::{reduce, MapNpcPlacement, Modal, ServerAction, UiEvent, UiModel};

fn open_prompt(model: &mut UiModel) {
    reduce(
        model,
        UiEvent::OpenNpcLocatePrompt {
            npcs: vec![MapNpcPlacement {
                name: "杂货商".into(),
                x: 1280,
                y: 640,
                ..Default::default()
            }],
        },
    );
}

#[test]
fn locate_button_opens_the_source_input_prompt() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    open_prompt(&mut model);

    // Assert
    assert!(matches!(
        &model.modal,
        Some(Modal::Input { prompt, .. }) if prompt == "请输入NPC名称或坐标："
    ));
}

#[test]
fn coordinates_auto_move_to_the_source_cell() {
    // Arrange
    let mut model = UiModel::default();
    open_prompt(&mut model);

    // Act
    let actions = reduce(&mut model, UiEvent::ModalInput("17,70".into()));

    // Assert
    assert_eq!(
        actions,
        vec![ServerAction::NavigateNpc {
            name: String::new(),
            x: 17 * 128,
            y: 70 * 64,
        }]
    );
    assert!(model.modal.is_none());
}

#[test]
fn an_npc_name_auto_moves_to_its_declared_position() {
    // Arrange
    let mut model = UiModel::default();
    open_prompt(&mut model);

    // Act
    let actions = reduce(&mut model, UiEvent::ModalInput("杂货商".into()));

    // Assert
    assert_eq!(
        actions,
        vec![ServerAction::NavigateNpc {
            name: "杂货商".into(),
            x: 1280,
            y: 640,
        }]
    );
}

#[test]
fn an_unknown_npc_name_shows_the_source_message() {
    // Arrange
    let mut model = UiModel::default();
    open_prompt(&mut model);

    // Act
    let actions = reduce(&mut model, UiEvent::ModalInput("铁匠".into()));

    // Assert
    assert!(actions.is_empty());
    assert!(matches!(
        &model.modal,
        Some(xlqy_core::Modal::Notice { msg, .. })
            if msg == "当前地图没有您要找的NPC或者此NPC不能自动查找"
    ));
    assert_eq!(model.chat_notice, None);
}

#[test]
fn minimap_click_auto_moves_to_the_world_point() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    let actions = reduce(&mut model, UiEvent::MinimapWalk { x: 900, y: 450 });

    // Assert
    assert_eq!(
        actions,
        vec![ServerAction::NavigateNpc {
            name: String::new(),
            x: 900,
            y: 450,
        }]
    );
}
