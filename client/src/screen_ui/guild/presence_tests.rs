//! 客户端在线 / 网页端在线 painted beside online guild members.
use super::view;
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{
    GuildMember, GuildSnap, OnlineClient, UiModel, WindowId, WindowState, WorldSnapshot,
};
use xlqy_testkit::UiRenderTree;

#[test]
fn guild_member_names_append_the_online_client_and_offline_rows_stay_plain() {
    // Arrange
    let member = |name: &str, online: bool, online_client: OnlineClient| GuildMember {
        name: name.into(),
        online,
        online_client,
        ..Default::default()
    };
    let world = WorldSnapshot {
        guild: GuildSnap {
            name: "青云会".into(),
            members: vec![
                member("甲", true, OnlineClient::Desktop),
                member("乙", true, OnlineClient::Web),
                member("丙", false, OnlineClient::Web),
            ],
            ..Default::default()
        },
        ..Default::default()
    };
    let mut model = UiModel::default();
    model.windows.insert(
        WindowId::Guild,
        WindowState {
            open: true,
            ..Default::default()
        },
    );
    model.z_order.push(WindowId::Guild);
    let data = xlqy_core::build_view(&model, &world)
        .guild
        .expect("guild window");
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();

    // Act
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| {
            let mut interactive = Vec::new();
            let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
            view::draw(ui, &mut frame, &data);
        },
    );

    // Assert
    let name = |index: usize| {
        trace
            .nodes
            .iter()
            .find(|node| node.id == format!("guild.member.{index}.name"))
            .and_then(|node| node.components.text_value.clone())
    };
    assert_eq!(name(0).as_deref(), Some("甲 客户端在线"));
    assert_eq!(name(1).as_deref(), Some("乙 网页端在线"));
    assert_eq!(name(2).as_deref(), Some("丙"));
}
