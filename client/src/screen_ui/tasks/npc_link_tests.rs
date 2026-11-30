use super::npc_link::{self, cell_text, link_colour, semantic_id, LINK, LINK_HOVER};
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use crate::ui::{TaskNpcLink, UiEvent};
use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

const TEXT: egui::Color32 = egui::Color32::from_rgb(229, 221, 188);

fn link() -> TaskNpcLink {
    TaskNpcLink {
        name: "村长".into(),
        x: 1_300,
        y: 700,
        source_x: 10,
        source_y: 10,
    }
}

fn render(ctx: &egui::Context, input: Vec<egui::Event>) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let mut interactive = Vec::new();
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
            ..Default::default()
        },
        |_| {
            egui::Area::new("task-link-test".into())
                .fixed_pos(egui::Pos2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_size(egui::vec2(309.0, 376.0));
                    let mut frame = ScreenFrame::new(
                        SourcePlane::from_viewport(bounds),
                        &mut interactive,
                        &mut events,
                        &mut trace,
                    );
                    npc_link::paint(ui, &mut frame, &link(), 0, (26.0, 230.0), TEXT);
                });
        },
    );
    (trace, events)
}

fn link_centre(trace: &UiRenderTree) -> egui::Pos2 {
    let node = trace
        .nodes
        .iter()
        .find(|node| node.id == semantic_id(0))
        .unwrap();
    let rect = node.rect.as_ref().unwrap();
    egui::pos2(
        (rect.x as f32 + rect.width as f32 / 2.0) / 100.0,
        (rect.y as f32 + rect.height as f32 / 2.0) / 100.0,
    )
}

#[test]
fn link_colours_follow_the_source_rich_text_rule() {
    // Arrange
    let states = [false, true];

    // Act
    let colours = states.map(link_colour);

    // Assert
    assert_eq!(colours, [LINK, LINK_HOVER]);
    assert_eq!(LINK, egui::Color32::from_rgb(150, 255, 150));
    assert_eq!(LINK_HOVER, egui::Color32::from_rgb(255, 255, 10));
}

#[test]
fn the_link_line_prints_the_name_then_the_source_cell() {
    // Arrange
    let ctx = egui::Context::default();

    // Act
    let (trace, _) = render(&ctx, Vec::new());

    // Assert
    assert_eq!(cell_text(&link()), "[10,10]");
    let node = trace
        .nodes
        .iter()
        .find(|node| node.id == semantic_id(0))
        .unwrap();
    assert_eq!(node.components.text_value.as_deref(), Some("村长"));
    assert!(format!("{:?}", node.paint).contains("村长[10,10]"));
}

#[test]
fn clicking_the_link_emits_the_shared_auto_find_event() {
    // Arrange
    let ctx = egui::Context::default();
    render(&ctx, Vec::new());
    let (trace, _) = render(&ctx, Vec::new());
    let pos = link_centre(&trace);
    render(&ctx, vec![egui::Event::PointerMoved(pos)]);

    // Act
    let mut events = Vec::new();
    for pressed in [true, false] {
        events.extend(
            render(
                &ctx,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            )
            .1,
        );
    }

    // Assert
    assert_eq!(events.len(), 1);
    assert!(matches!(
        &events[0],
        UiEvent::AutoFindNpc { name, x: 1_300, y: 700 } if name == "村长"
    ));
}

#[test]
fn hovering_the_link_switches_to_the_hover_colour() {
    // Arrange
    let ctx = egui::Context::default();
    render(&ctx, Vec::new());
    let (trace, _) = render(&ctx, Vec::new());
    let pos = link_centre(&trace);

    // Act
    render(&ctx, vec![egui::Event::PointerMoved(pos)]);
    let (hovered, _) = render(&ctx, Vec::new());

    // Assert
    let node = hovered
        .nodes
        .iter()
        .find(|node| node.id == semantic_id(0))
        .unwrap();
    assert!(format!("{:?}", node.paint).contains("#ffff0a"));
}

#[test]
fn the_traced_link_text_fits_its_clickable_name_rect() {
    // Arrange
    let ctx = egui::Context::default();

    // Act
    let (trace, _) = render(&ctx, Vec::new());

    // Assert: the node is the name hyperlink; its observed text is the name
    // alone, so the trailing [X,Y] cell no longer reads as overflowing text.
    let node = trace
        .nodes
        .iter()
        .find(|node| node.id == semantic_id(0))
        .unwrap();
    let rect = node.rect.as_ref().unwrap();
    let size = node.components.text_layout_size.unwrap();
    assert!(size[0] <= rect.width && size[1] <= rect.height, "{size:?} vs {rect:?}");
}
