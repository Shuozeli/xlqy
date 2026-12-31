use bevy_egui::egui;
use xlqy_core::wayfinding::places::Here;
use xlqy_core::wayfinding::{LinkKind, LinkTarget, QuestText};
use xlqy_testkit::UiRenderTree;

use super::detail_text::{paint_wrapped, DetailLine};
use super::npc_link::{self, link_colour, semantic_id, text_link_id, NpcLine, LINK, LINK_HOVER};
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use crate::ui::UiEvent;

const TEXT: egui::Color32 = egui::Color32::from_rgb(229, 221, 188);

fn target() -> LinkTarget {
    LinkTarget { kind: LinkKind::Person, name: "村长".into(), map: None, cell: None }
}

fn link() -> NpcLine {
    NpcLine {
        shown: "村长".into(),
        place: "[10,10]".into(),
        event: npc_link::go_to(&target()),
    }
}

fn render(ctx: &egui::Context, input: Vec<egui::Event>) -> (UiRenderTree, Vec<UiEvent>) {
    render_with(ctx, input, |ui, frame| {
        npc_link::paint(ui, frame, &link(), 0, (26.0, 230.0), TEXT);
    })
}

/// The 《序言》 text as the task window shows it.
fn render_prologue(ctx: &egui::Context, input: Vec<egui::Event>) -> (UiRenderTree, Vec<UiEvent>) {
    render_with(ctx, input, |ui, frame| {
        let quest = QuestText {
            quest: "序言",
            description: "初到杭州，巧遇故人<color=10,250,200>韩闯[30,143</color>]!谁料到",
            ..Default::default()
        };
        let lines = quest.description_lines().into_iter().map(|runs| DetailLine::quest(runs, TEXT));
        paint_wrapped(ui, frame, lines.collect(), (26.0, 230.0, 200.0, 100.0));
    })
}

fn render_with(
    ctx: &egui::Context,
    input: Vec<egui::Event>,
    paint: impl Fn(&mut egui::Ui, &mut ScreenFrame<'_>),
) -> (UiRenderTree, Vec<UiEvent>) {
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
                    paint(ui, &mut frame);
                });
        },
    );
    (trace, events)
}

/// Press and release at one point.
fn click(pos: egui::Pos2, mut render: impl FnMut(Vec<egui::Event>) -> Vec<UiEvent>) -> Vec<UiEvent> {
    render(vec![egui::Event::PointerMoved(pos)]);
    [true, false]
        .into_iter()
        .flat_map(|pressed| {
            render(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }])
        })
        .collect()
}

fn link_centre(trace: &UiRenderTree, id: &str) -> egui::Pos2 {
    let node = trace
        .nodes
        .iter()
        .find(|node| node.id == id)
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
    let node = trace
        .nodes
        .iter()
        .find(|node| node.id == semantic_id(0))
        .unwrap();
    assert_eq!(node.components.text_value.as_deref(), Some("村长"));
    assert!(format!("{:?}", node.paint).contains("村长[10,10]"));
}

#[test]
fn clicking_the_link_emits_the_walk_to_its_target() {
    // Arrange
    let ctx = egui::Context::default();
    render(&ctx, Vec::new());
    let (trace, _) = render(&ctx, Vec::new());

    // Act
    let events = click(link_centre(&trace, &semantic_id(0)), |input| render(&ctx, input).1);

    // Assert
    assert!(matches!(&events[..], [UiEvent::GoTo(link)] if *link == target()));
}

#[test]
fn clicking_the_name_inside_the_text_walks_to_han_chuang() {
    // Arrange: the step lists nobody, the name is only coloured.
    let ctx = egui::Context::default();
    render_prologue(&ctx, Vec::new());
    let (trace, _) = render_prologue(&ctx, Vec::new());

    // Act
    let at = link_centre(&trace, &text_link_id(0));
    let events = click(at, |input| render_prologue(&ctx, input).1);
    let beside = click(at - egui::vec2(80.0, 0.0), |input| render_prologue(&ctx, input).1);

    // Assert
    let [UiEvent::GoTo(link)] = &events[..] else { panic!("no link") };
    let here = Here { map: "杭州城", pos: (1_000.0, 1_000.0) };
    assert_eq!(link.name, "韩闯");
    assert_eq!(link.place(here).map(|place| place.map).as_deref(), Some("杭州城"));
    assert!(beside.is_empty());
}

#[test]
fn hovering_the_link_switches_to_the_hover_colour() {
    // Arrange
    let ctx = egui::Context::default();
    render(&ctx, Vec::new());
    let (trace, _) = render(&ctx, Vec::new());
    let pos = link_centre(&trace, &semantic_id(0));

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
