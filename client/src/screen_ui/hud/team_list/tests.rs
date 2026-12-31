use bevy_egui::egui;
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use crate::ui::{Gender, OnlineClient, PlayerMenuSource, TeamMember, UiEvent, WorldSnapshot};

fn world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "队长甲".into();
    world.char.life = [450, 600];
    world.team.leader = "队长甲".into();
    world.team.is_leader = true;
    world.team.members = vec![
        TeamMember {
            name: "队长甲".into(),
            prof: "释家".into(),
            hp: [600, 600],
            is_leader: true,
            ..Default::default()
        },
        TeamMember {
            name: "队员乙".into(),
            prof: "道家".into(),
            gender: Gender::Female,
            hp: [100, 400],
            online_client: OnlineClient::Web,
            ..Default::default()
        },
    ];
    world
}

/// Two-frame click: egui reports `clicked` on the release frame.
fn press(pos: egui::Pos2, button: egui::PointerButton) -> [Vec<egui::Event>; 2] {
    let event = |pressed| egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Default::default(),
    };
    [
        vec![egui::Event::PointerMoved(pos), event(true)],
        vec![event(false)],
    ]
}

fn run(
    context: &egui::Context,
    world: &WorldSnapshot,
    top: f32,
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
            super::draw(ui, &mut frame, world, top);
        },
    );
    (events, trace)
}

fn click(world: &WorldSnapshot, pos: egui::Pos2, button: egui::PointerButton) -> Vec<UiEvent> {
    let context = egui::Context::default();
    run(&context, world, 18.0, Vec::new());
    let [down, up] = press(pos, button);
    let mut events = run(&context, world, 18.0, down).0;
    events.extend(run(&context, world, 18.0, up).0);
    events
}

fn node<'a>(trace: &'a UiRenderTree, id: &str) -> &'a xlqy_testkit::UiRenderNode {
    trace
        .nodes
        .iter()
        .find(|node| node.id == id)
        .unwrap_or_else(|| panic!("missing {id}"))
}

#[test]
fn list_starts_below_the_visible_minimap_like_draw_list() {
    // Arrange + Act
    let hidden = super::top(false, Some(120.0), 0);
    let small = super::top(true, Some(120.0), 0);
    let large = super::top(true, Some(240.0), 1);
    let loading = super::top(true, None, 1);

    // Assert
    assert_eq!([hidden, small, large, loading], [18.0, 138.0, 258.0, 258.0]);
}

#[test]
fn rows_paint_source_frame_name_and_life_bar_at_source_offsets() {
    // Arrange
    let context = egui::Context::default();

    // Act
    let (_, trace) = run(&context, &world(), 138.0, Vec::new());

    // Assert
    let first = node(&trace, "hud.team-list.0").rect.unwrap();
    let second = node(&trace, "hud.team-list.1");
    assert_eq!(
        (first.x, first.y, first.width, first.height),
        (66400, 13800, 13500, 3700)
    );
    assert_eq!(second.rect.unwrap().y, 13800 + 3600);
    assert!(matches!(
        second.paint.as_slice(),
        [UiPaintTrace::Image { asset_id, .. }] if asset_id == "team-list#5"
    ));
    let name = node(&trace, "hud.team-list.1.name");
    assert_eq!(name.rect.unwrap().x, 66900);
    assert!(matches!(
        name.paint.as_slice(),
        [UiPaintTrace::Text { value, role, .. }] if value == "队员乙" && role == "team-member"
    ));
    assert!(matches!(
        node(&trace, "hud.team-list.0.name").paint.as_slice(),
        [UiPaintTrace::Text { role, color, .. }] if role == "team-leader" && color == "#ffff83"
    ));
    // Own row reads the live character life (450/600); member 乙 is 100/400.
    let own = node(&trace, "hud.team-list.0.life").rect.unwrap();
    let other = node(&trace, "hud.team-list.1.life").rect.unwrap();
    assert_eq!((own.x, own.y, own.width), (66800, 13800 + 2700, 7125));
    assert_eq!(other.width, 2375);
}

#[test]
fn a_member_who_is_offline_is_grey_says_so_and_has_an_empty_life_bar() {
    // Arrange
    let context = egui::Context::default();
    let mut world = world();
    world.team.members[1].online_client = OnlineClient::Unknown;

    // Act
    let (_, trace) = run(&context, &world, 18.0, Vec::new());

    // Assert
    assert!(matches!(
        node(&trace, "hud.team-list.1.name").paint.as_slice(),
        [UiPaintTrace::Text { value, color, .. }] if value == "队员乙 离线" && color == "#a0a0a0"
    ));
    assert_eq!(node(&trace, "hud.team-list.1.life").rect.unwrap().width, 0);
}

#[test]
fn nothing_is_drawn_without_a_team() {
    // Arrange
    let context = egui::Context::default();
    let mut world = world();
    world.team.members.clear();

    // Act
    let (_, trace) = run(&context, &world, 18.0, Vec::new());

    // Assert
    assert!(trace.nodes.is_empty());
}

#[test]
fn right_click_on_a_row_opens_its_member_menu_at_the_cursor() {
    // Arrange
    let pos = egui::pos2(700.0, 18.0 + 36.0 + 10.0);

    // Act
    let events = click(&world(), pos, egui::PointerButton::Secondary);

    // Assert
    assert!(events.iter().any(|event| matches!(
        event,
        UiEvent::PlayerMenuOpened(menu)
            if menu.name == "队员乙"
                && menu.anchor == [700, 64]
                && menu.source == PlayerMenuSource::TeamHud { member_index: 1 }
    )));
}

#[test]
fn left_click_on_a_row_does_not_open_the_menu() {
    // Arrange
    let pos = egui::pos2(700.0, 30.0);

    // Act
    let events = click(&world(), pos, egui::PointerButton::Primary);

    // Assert
    assert!(!events
        .iter()
        .any(|event| matches!(event, UiEvent::PlayerMenuOpened(_))));
}
