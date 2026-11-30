use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use crate::ui::{ChatLine, ChatPlayerAction, UiEvent, UiModel, WorldSnapshot};

fn run(
    context: &egui::Context,
    world: &WorldSnapshot,
    model: &UiModel,
    modifiers: egui::Modifiers,
    input: Vec<egui::Event>,
) -> (Vec<UiEvent>, UiRenderTree) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut events = Vec::new();
    let mut trace = UiRenderTree::default();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
            modifiers,
            ..Default::default()
        },
        |ui| {
            let mut rects = Vec::new();
            let mut frame = ScreenFrame::new(
                SourcePlane::from_viewport(bounds),
                &mut rects,
                &mut events,
                &mut trace,
            );
            super::log::draw(ui, &mut frame, world, model);
            super::player_menu::draw(ui, &mut frame, model);
        },
    );
    (events, trace)
}

fn click(
    world: &WorldSnapshot,
    model: &UiModel,
    pos: egui::Pos2,
    button: egui::PointerButton,
    modifiers: egui::Modifiers,
) -> Vec<UiEvent> {
    let context = egui::Context::default();
    run(&context, world, model, modifiers, Vec::new());
    let event = |pressed| egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers,
    };
    let mut events = run(
        &context,
        world,
        model,
        modifiers,
        vec![egui::Event::PointerMoved(pos), event(true)],
    )
    .0;
    events.extend(run(&context, world, model, modifiers, vec![event(false)]).0);
    events
}

fn world_chat() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "社交甲".into();
    std::sync::Arc::make_mut(&mut world.chat_log).push(ChatLine {
        channel: 0,
        from: "社交乙".into(),
        to: String::new(),
        text: "世界频道组队#1E".into(),
        item_receipt: false,
    });
    world
}

/// The newest chat line's sender cell, `(11, 478)` on the source plane.
const SENDER: egui::Pos2 = egui::pos2(20.0, 484.0);

#[test]
fn ctrl_right_click_on_a_world_speaker_opens_the_chat_menu() {
    // Arrange
    let world = world_chat();

    // Act
    let events = click(
        &world,
        &UiModel::default(),
        SENDER,
        egui::PointerButton::Secondary,
        egui::Modifiers::CTRL,
    );

    // Assert
    assert!(events.iter().any(|event| matches!(
        event,
        UiEvent::ChatPlayerMenuOpened { name, x: 20, y: 484 } if name == "社交乙"
    )));
}

#[test]
fn plain_right_click_keeps_the_source_ctrl_gate() {
    // Arrange
    let world = world_chat();

    // Act
    let events = click(
        &world,
        &UiModel::default(),
        SENDER,
        egui::PointerButton::Secondary,
        egui::Modifiers::NONE,
    );

    // Assert
    assert!(!events
        .iter()
        .any(|event| matches!(event, UiEvent::ChatPlayerMenuOpened { .. })));
}

#[test]
fn emote_code_in_world_chat_is_painted_as_plain_text() {
    // Arrange
    let context = egui::Context::default();

    // Act
    let (_, trace) = run(
        &context,
        &world_chat(),
        &UiModel::default(),
        egui::Modifiers::NONE,
        Vec::new(),
    );

    // Assert
    let painted = trace
        .nodes
        .iter()
        .flat_map(|node| node.paint.iter())
        .any(|paint| matches!(
            paint,
            xlqy_testkit::UiPaintTrace::Text { value, .. } if value == "【公】社交乙：世界频道组队#1E"
        ));
    assert!(painted);
}

#[test]
fn every_menu_item_emits_its_typed_action_in_source_order() {
    for (index, expected) in ChatPlayerAction::ALL.into_iter().enumerate() {
        // Arrange
        let mut model = UiModel::default();
        model.chat_player_menu = Some("社交乙".into());
        model.chat_player_menu_anchor = [120, 380];
        let pos = egui::pos2(140.0, 380.0 + index as f32 * 15.0 + 7.0);

        // Act
        let events = click(
            &WorldSnapshot::default(),
            &model,
            pos,
            egui::PointerButton::Primary,
            egui::Modifiers::NONE,
        );

        // Assert
        assert!(
            events.iter().any(
                |event| matches!(event, UiEvent::ChatPlayerAction(action) if *action == expected)
            ),
            "item {index} did not emit {expected:?}"
        );
    }
}

#[test]
fn menu_panel_holds_five_source_sized_items() {
    // Arrange
    let context = egui::Context::default();
    let mut model = UiModel::default();
    model.chat_player_menu = Some("社交乙".into());
    model.chat_player_menu_anchor = [120, 380];

    // Act
    let (_, trace) = run(
        &context,
        &WorldSnapshot::default(),
        &model,
        egui::Modifiers::NONE,
        Vec::new(),
    );

    // Assert
    let panel = trace
        .nodes
        .iter()
        .find(|node| node.id == "hud.chat.player-menu")
        .and_then(|node| node.rect)
        .expect("menu panel");
    assert_eq!((panel.x, panel.width, panel.height), (12000, 4000, 7500));
    assert!(trace
        .nodes
        .iter()
        .any(|node| node.id == "hud.chat.player-menu.4"));
}
