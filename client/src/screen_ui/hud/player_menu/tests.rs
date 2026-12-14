use bevy_egui::egui;
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use crate::ui::{PlayerMenu, PlayerMenuAction, PlayerMenuSource, UiEvent, UiModel, WorldSnapshot};

fn model(source: PlayerMenuSource, name: &str) -> UiModel {
    let mut model = UiModel::default();
    model.player_menu = Some(PlayerMenu {
        source,
        name: name.into(),
        anchor: [600, 60],
    });
    model
}

fn leader_world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "队长甲".into();
    world.team.is_leader = true;
    world
}

fn run(
    context: &egui::Context,
    world: &WorldSnapshot,
    model: &UiModel,
    input: Vec<egui::Event>,
) -> (Vec<UiEvent>, UiRenderTree) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut events = Vec::new();
    let mut trace = UiRenderTree::default();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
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
            super::draw(ui, &mut frame, world, model);
        },
    );
    (events, trace)
}

fn click(world: &WorldSnapshot, model: &UiModel, pos: egui::Pos2) -> Vec<UiEvent> {
    let context = egui::Context::default();
    run(&context, world, model, Vec::new());
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let mut events = run(
        &context,
        world,
        model,
        vec![egui::Event::PointerMoved(pos), button(true)],
    )
    .0;
    events.extend(run(&context, world, model, vec![button(false)]).0);
    events
}

fn labels(trace: &UiRenderTree) -> Vec<String> {
    let mut items: Vec<_> = trace
        .nodes
        .iter()
        .filter(|node| node.id.starts_with("hud.player-menu."))
        .collect();
    items.sort_by_key(|node| node.rect.map(|rect| rect.y));
    items
        .into_iter()
        .filter_map(|node| match node.paint.as_slice() {
            [UiPaintTrace::Text { value, .. }] => Some(value.clone()),
            _ => None,
        })
        .collect()
}

fn item_center(index: usize) -> egui::Pos2 {
    egui::pos2(620.0, 60.0 + index as f32 * 15.0 + 7.0)
}

#[test]
fn closed_menu_draws_nothing() {
    // Arrange
    let context = egui::Context::default();

    // Act
    let (_, trace) = run(&context, &leader_world(), &UiModel::default(), Vec::new());

    // Assert
    assert!(trace.nodes.is_empty());
}

#[test]
fn world_menu_lists_source_popmenu_items_at_the_cursor() {
    // Arrange
    let context = egui::Context::default();
    let model = model(
        PlayerMenuSource::World {
            nearby_index: Some(0),
            friend: false,
        },
        "路人乙",
    );

    // Act
    let (_, trace) = run(&context, &leader_world(), &model, Vec::new());

    // Assert
    let panel = trace
        .nodes
        .iter()
        .find(|node| node.id == "hud.player-menu")
        .and_then(|node| node.rect)
        .expect("menu panel");
    assert_eq!(
        (panel.x, panel.y, panel.width, panel.height),
        (60000, 6000, 4000, 13500)
    );
    // SOC-03 (f99c407b0): 属性/装备 inspect any player on the map, so the
    // full source PopMenu order is shown, then 申请.
    assert_eq!(
        labels(&trace),
        ["组队", "交易", "好友", "私聊", "属性", "装备", "帮派", "资料", "申请"]
    );
}

#[test]
fn world_menu_items_emit_their_typed_actions() {
    for (index, expected) in [
        PlayerMenuAction::Team,
        PlayerMenuAction::Trade,
        PlayerMenuAction::Friend,
        PlayerMenuAction::Whisper,
        PlayerMenuAction::Attributes,
        PlayerMenuAction::Equipment,
        PlayerMenuAction::Guild,
        PlayerMenuAction::Profile,
        PlayerMenuAction::Apply,
    ]
    .into_iter()
    .enumerate()
    {
        // Arrange
        let model = model(
            PlayerMenuSource::World {
                nearby_index: Some(0),
                friend: false,
            },
            "路人乙",
        );

        // Act
        let events = click(&leader_world(), &model, item_center(index));

        // Assert
        assert!(
            events.iter().any(
                |event| matches!(event, UiEvent::PlayerMenuAction(action) if *action == expected)
            ),
            "item {index} did not emit {expected:?}"
        );
    }
}

#[test]
fn leader_team_row_menu_items_emit_their_typed_actions() {
    for (index, expected) in [
        PlayerMenuAction::Whisper,
        PlayerMenuAction::Kick,
        PlayerMenuAction::Transfer,
        PlayerMenuAction::Leave,
    ]
    .into_iter()
    .enumerate()
    {
        // Arrange
        let model = model(PlayerMenuSource::TeamHud { member_index: 1 }, "队员乙");

        // Act
        let events = click(&leader_world(), &model, item_center(index));

        // Assert
        assert!(
            events.iter().any(
                |event| matches!(event, UiEvent::PlayerMenuAction(action) if *action == expected)
            ),
            "item {index} did not emit {expected:?}"
        );
    }
}

#[test]
fn own_row_menu_has_only_leave_and_an_outside_press_closes_it() {
    // Arrange
    let context = egui::Context::default();
    let model = model(PlayerMenuSource::TeamHud { member_index: 0 }, "队长甲");

    // Act
    let (_, trace) = run(&context, &leader_world(), &model, Vec::new());
    let (events, _) = run(
        &context,
        &leader_world(),
        &model,
        vec![
            egui::Event::PointerMoved(egui::pos2(100.0, 100.0)),
            egui::Event::PointerButton {
                pos: egui::pos2(100.0, 100.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );

    // Assert
    assert_eq!(labels(&trace), ["离开"]);
    assert!(events
        .iter()
        .any(|event| matches!(event, UiEvent::PlayerMenuClosed)));
}

fn press(pos: egui::Pos2) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed: true,
            modifiers: egui::Modifiers::CTRL,
        },
    ]
}

fn closes(events: &[UiEvent]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, UiEvent::PlayerMenuClosed))
}

#[test]
fn the_press_that_opens_the_menu_does_not_close_it() {
    // The world opens the menu on the press; the rounded anchor (600, 60)
    // lies just right of and below the real cursor.
    for reopened in [false, true] {
        // Arrange
        let context = egui::Context::default();
        let source = PlayerMenuSource::World {
            nearby_index: Some(0),
            friend: false,
        };
        let (open, closed) = (model(source, "路人乙"), UiModel::default());
        if reopened {
            run(&context, &leader_world(), &open, Vec::new());
        }
        run(&context, &leader_world(), &closed, Vec::new());

        // Act
        let cursor = egui::pos2(599.6, 59.6);
        let (opening, _) = run(&context, &leader_world(), &open, press(cursor));
        let (next, _) = run(&context, &leader_world(), &open, press(cursor));

        // Assert
        assert!(!closes(&opening), "reopened: {reopened}");
        assert!(closes(&next), "a later press outside still closes it");
    }
}
