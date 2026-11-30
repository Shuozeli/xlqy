//! SeeGroup window tests (SeeGroup.cpp).

use super::see_group::*;
use crate::screen_ui::root::SourcePlane;
use bevy_egui::egui;

fn viewport() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))
}

/// Renders one frame with `events`; returns (closed, emitted events, trace).
fn run(
    ctx: &egui::Context,
    guild: &xlqy_core::GuildSnap,
    events: Vec<egui::Event>,
) -> (bool, Vec<crate::ui::UiEvent>, xlqy_testkit::UiRenderTree) {
    let plane = SourcePlane::from_viewport(viewport());
    let mut interactive = Vec::new();
    let mut emitted = Vec::new();
    let mut trace = xlqy_testkit::UiRenderTree::default();
    let mut closed = false;
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport()),
            events,
            ..Default::default()
        },
        |_ui| {
            closed = draw(ctx, plane, guild, &mut interactive, &mut emitted, &mut trace);
        },
    );
    (closed, emitted, trace)
}

/// Hover, press and release at `center`; returns the release frame.
fn click(
    ctx: &egui::Context,
    guild: &xlqy_core::GuildSnap,
    center: egui::Pos2,
) -> (bool, Vec<crate::ui::UiEvent>) {
    // The Area's first frame is its invisible sizing pass, so egui has no
    // widget rects to hit-test until a second frame.
    run(ctx, guild, Vec::new());
    run(ctx, guild, vec![egui::Event::PointerMoved(center)]);
    run(
        ctx,
        guild,
        vec![egui::Event::PointerButton {
            pos: center,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let (closed, emitted, _) = run(
        ctx,
        guild,
        vec![egui::Event::PointerButton {
            pos: center,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    (closed, emitted)
}

#[test]
fn see_group_renders_the_menpai_panel_claims_its_pointer_and_closes_on_click() {
    // Arrange
    let guild = xlqy_core::GuildSnap {
        name: "青云帮".into(),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let plane = SourcePlane::from_viewport(viewport());
    let close = super::layout::CLOSE;
    let close_center = plane.rect(close.0, close.1, close.2, close.3).center();

    // Act
    let (first_closed, _, trace) = run(&ctx, &guild, Vec::new());
    let (closed, _) = click(&ctx, &guild, close_center);

    // Assert
    assert!(!first_closed);
    assert!(trace.nodes.iter().any(|node| node.id == "window.SeeGroup"));
    assert!(trace.nodes.iter().any(|node| node.id == "window.SeeGroup.panel"));
    assert_eq!(RECT, (150.0, 50.0, 480.0, 376.0));
    assert!(closed, "clicking close button should dismiss SeeGroup");
}

#[test]
fn see_group_apply_and_invite_buttons_emit_their_action_and_close() {
    for (index, invite) in [(0usize, false), (1, true)] {
        // Arrange
        let guild = xlqy_core::GuildSnap {
            name: "青云帮".into(),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let plane = SourcePlane::from_viewport(viewport());
        let rect = BUTTONS[index].1;
        let center = plane.rect(rect.0, rect.1, rect.2, rect.3).center();

        // Act
        let (closed, events) = click(&ctx, &guild, center);

        // Assert
        assert!(closed);
        assert!(matches!(
            events.as_slice(),
            [crate::ui::UiEvent::SeeGroupAction { invite: emitted }] if *emitted == invite
        ));
    }
}

#[test]
fn see_group_shows_the_seven_source_values_and_the_title_column() {
    // Arrange
    let guild = xlqy_core::GuildSnap {
        name: "青云帮".into(),
        master: "帮主甲".into(),
        level: 3,
        exp: 120,
        fame: 45,
        money: 6_000,
        member_count: 1,
        members: vec![xlqy_core::world::GuildMember {
            name: "帮主甲".into(),
            rank: "帮主".into(),
            title: "掌门".into(),
            level: 50,
            ..Default::default()
        }],
        ..Default::default()
    };
    let ctx = egui::Context::default();

    // Act
    let (_, _, trace) = run(&ctx, &guild, Vec::new());

    // Assert
    assert_eq!(
        summary(&guild),
        ["青云帮", "帮主甲", "3", "120", "45", "6000", "1"].map(String::from)
    );
    for column in 0..3 {
        let id = format!("window.SeeGroup.member.0.{column}");
        assert!(trace.nodes.iter().any(|node| node.id == id), "{id}");
    }
    assert!(!trace
        .nodes
        .iter()
        .any(|node| node.id == "window.SeeGroup.member.0.3"));
}

#[test]
fn a_player_of_the_viewers_own_guild_opens_menpai_instead() {
    // Arrange
    let inspected = xlqy_core::GuildSnap {
        name: "青云帮".into(),
        ..Default::default()
    };

    // Act
    let own = is_own_guild(&inspected, "青云帮");

    // Assert
    assert!(own);
    assert!(!is_own_guild(&inspected, "别的帮"));
    assert!(!is_own_guild(&inspected, ""));
}
