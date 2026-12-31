use bevy_egui::egui;
use xlqy_testkit::{LogicalRect, UiRenderTree};

use crate::screen_ui::root::SourcePlane;

pub(super) struct LoginHarness {
    context: egui::Context,
    plane: SourcePlane,
    pub(super) state: xlqy_app::SessionState,
    trace: UiRenderTree,
}

impl LoginHarness {
    pub(super) fn new(play_mode: Option<xlqy_app::PlayMode>) -> Self {
        Self {
            context: egui::Context::default(),
            plane: SourcePlane::from_viewport(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            state: xlqy_app::SessionState {
                play_mode,
                ..Default::default()
            },
            trace: UiRenderTree::default(),
        }
    }

    pub(super) fn frame(&mut self, input: Vec<egui::Event>) -> Vec<xlqy_app::SessionEvent> {
        let mut interactive = Vec::new();
        let mut events = Vec::new();
        self.trace = UiRenderTree::default();
        let raw = egui::RawInput {
            screen_rect: Some(self.plane.rect),
            events: input,
            ..Default::default()
        };
        let context = self.context.clone();
        let _ = self.context.run_ui(raw, |_| {
            super::login::draw(
                &context,
                self.plane,
                &self.state,
                &mut interactive,
                &mut events,
                &mut self.trace,
            );
        });
        events
    }

    pub(super) fn rect(&self, id: &str) -> Option<LogicalRect> {
        self.trace
            .nodes
            .iter()
            .find(|node| node.id == id)
            .and_then(|node| node.rect.clone())
    }

    pub(super) fn click(&mut self, id: &str) -> Vec<xlqy_app::SessionEvent> {
        let rect = self.rect(id).expect("clickable node");
        let pos = egui::pos2(
            (rect.x + rect.width / 2) as f32 / 100.0,
            (rect.y + rect.height / 2) as f32 / 100.0,
        );
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        let mut events = Vec::new();
        for pressed in [true, false] {
            events.extend(self.frame(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }]));
        }
        events
    }
}

fn label(trace: &UiRenderTree, id: &str) -> Option<String> {
    trace
        .nodes
        .iter()
        .find(|node| node.id == id)
        .and_then(|node| node.paint.first())
        .and_then(|paint| match paint {
            xlqy_testkit::UiPaintTrace::Text { value, .. } => Some(value.clone()),
            _ => None,
        })
}

#[test]
fn online_login_shows_a_small_offline_button_in_the_bottom_right_corner() {
    // Arrange
    let mut login = LoginHarness::new(Some(xlqy_app::PlayMode::Online));

    // Act
    login.frame(Vec::new());

    // Assert
    let switch = login
        .rect("session.login.play-mode-switch")
        .expect("switch");
    let submit = login.rect("session.login.submit").expect("submit");
    let panel = login.rect("session.login.panel").expect("panel");
    assert!(switch.width * switch.height < submit.width * submit.height);
    assert!(switch.height <= 1800);
    assert!(switch.x > panel.x + panel.width && switch.y > panel.y + panel.height);
    assert!(switch.x + switch.width <= 80000 && switch.y + switch.height <= 60000);
    assert_eq!(
        label(&login.trace, "session.login.play-mode-switch").as_deref(),
        Some("单机版")
    );
    assert_eq!(
        label(&login.trace, "session.login.play-mode").as_deref(),
        Some("当前：联网版")
    );
}

#[test]
fn offline_login_offers_the_online_mode() {
    // Arrange
    let mut login = LoginHarness::new(Some(xlqy_app::PlayMode::Offline));

    // Act
    login.frame(Vec::new());

    // Assert
    assert_eq!(
        label(&login.trace, "session.login.play-mode-switch").as_deref(),
        Some("联网版")
    );
    assert_eq!(
        label(&login.trace, "session.login.play-mode").as_deref(),
        Some("当前：单机版")
    );
}

#[test]
fn clicking_the_mode_button_emits_the_switch_event() {
    // Arrange
    let mut login = LoginHarness::new(Some(xlqy_app::PlayMode::Online));
    login.frame(Vec::new());

    // Act
    let events = login.click("session.login.play-mode-switch");

    // Assert
    assert_eq!(events, vec![xlqy_app::SessionEvent::SwitchPlayMode]);
}

#[test]
fn unknown_play_mode_draws_no_mode_controls() {
    // Arrange
    let mut login = LoginHarness::new(None);

    // Act
    login.frame(Vec::new());

    // Assert
    assert!(login.rect("session.login.play-mode").is_none());
    assert!(login.rect("session.login.play-mode-switch").is_none());
    assert!(login.rect("session.login.submit").is_some());
}

#[test]
fn connecting_auto_login_locks_submit_shows_status_and_allows_cancel() {
    // Arrange
    let mut login = LoginHarness::new(Some(xlqy_app::PlayMode::Online));
    login.state = xlqy_app::SessionState::remembered_login(
        "player",
        "少侠",
        xlqy_app::ResumeToken("tok".into()),
    );
    login.frame(Vec::new());

    // Act: trying to submit again (click or Enter) is blocked; cancel emits BackToLogin.
    let submit_events = login.click("session.login.submit");
    let enter_events = login.frame(vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }]);
    let cancel_events = login.click("session.login.cancel");

    // Assert
    assert!(submit_events.is_empty(), "cannot submit login while connecting");
    assert!(enter_events.is_empty(), "Enter must not submit while connecting");
    assert_eq!(cancel_events, vec![xlqy_app::SessionEvent::BackToLogin]);
    assert!(login.rect("session.login.clear").is_none());
    assert_eq!(
        label(&login.trace, "session.login.status").as_deref(),
        Some("正在登录服务器，请稍等………")
    );
    let submit_node = login
        .trace
        .nodes
        .iter()
        .find(|node| node.id == "session.login.submit")
        .expect("submit node");
    assert!(submit_node.components.interaction_disabled);
}
