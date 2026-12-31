//! 客户端在线 / 网页端在线 painted beside team members and the selected friend.
use super::*;
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{
    FriendRow, OnlineClient, TeamMember, TeamSnap, UiModel, WindowId, WindowState, WorldSnapshot,
};
use xlqy_testkit::UiRenderTree;

fn render(window: WindowId, world: &WorldSnapshot) -> UiRenderTree {
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut model = UiModel::default();
    model.windows.insert(
        window,
        WindowState {
            open: true,
            ..Default::default()
        },
    );
    model.z_order.push(window);
    let view = xlqy_core::build_view(&model, world);
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| {
            let mut interactive = Vec::new();
            let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
            view::draw(
                ui,
                &mut frame,
                &ScreenAssets::default(),
                window,
                &view,
                world,
            );
        },
    );
    trace
}

fn text_of<'a>(trace: &'a UiRenderTree, id: &str) -> Option<&'a str> {
    trace
        .nodes
        .iter()
        .find(|node| node.id == id)
        .and_then(|node| node.components.text_value.as_deref())
}

#[test]
fn team_member_rows_append_the_online_client_or_that_they_are_offline() {
    // Arrange
    let world = WorldSnapshot {
        team: TeamSnap {
            members: vec![
                TeamMember {
                    name: "甲".into(),
                    online_client: OnlineClient::Desktop,
                    ..Default::default()
                },
                TeamMember {
                    name: "乙".into(),
                    online_client: OnlineClient::Web,
                    ..Default::default()
                },
                TeamMember {
                    name: "丙".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        ..Default::default()
    };

    // Act
    let trace = render(WindowId::Team, &world);

    // Assert
    assert_eq!(
        text_of(&trace, "team.member.0.label"),
        Some("甲 客户端在线")
    );
    assert_eq!(
        text_of(&trace, "team.member.1.label"),
        Some("乙 网页端在线")
    );
    assert_eq!(text_of(&trace, "team.member.2.label"), Some("丙 离线"));
}

#[test]
fn selected_online_friend_shows_its_client_beside_the_row() {
    // Arrange
    let world = WorldSnapshot {
        friends: vec![FriendRow {
            name: "丙".into(),
            online: true,
            online_client: OnlineClient::Web,
            ..Default::default()
        }],
        ..Default::default()
    };

    // Act
    let trace = render(WindowId::Friend, &world);

    // Assert
    assert_eq!(text_of(&trace, "friend.presence"), Some("网页端在线"));
    assert_eq!(text_of(&trace, "friend.offline-favor"), None);
}

#[test]
fn selected_offline_friend_keeps_the_inline_favor() {
    // Arrange
    let world = WorldSnapshot {
        friends: vec![FriendRow {
            name: "丁".into(),
            favor: 7,
            online_client: OnlineClient::Desktop,
            ..Default::default()
        }],
        ..Default::default()
    };

    // Act
    let trace = render(WindowId::Friend, &world);

    // Assert
    assert_eq!(text_of(&trace, "friend.offline-favor"), Some("好感：7"));
    assert_eq!(text_of(&trace, "friend.presence"), None);
}
