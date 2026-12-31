use super::*;
use crate::screen_ui::root::SourcePlane;
use xlqy_app::{SessionEvent, SessionScreen, SessionState};
use xlqy_testkit::UiRenderTree;

struct SessionFixture {
    context: egui::Context,
    state: SessionState,
}

impl SessionFixture {
    fn new(screen: SessionScreen) -> Self {
        let context = egui::Context::default();
        context.set_fonts(crate::screen_ui::fonts::definitions());
        let mut fixture = Self {
            context,
            state: SessionState {
                screen,
                ..Default::default()
            },
        };
        fixture.frame(Vec::new());
        fixture
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> (Vec<SessionEvent>, egui::FullOutput) {
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let plane = SourcePlane::from_viewport(bounds);
        let mut interactive = Vec::new();
        let mut session_events = Vec::new();
        let mut trace = UiRenderTree::default();
        let output = self.context.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| {
                crate::screen_ui::session::draw(
                    ui.ctx(),
                    plane,
                    &self.state,
                    &mut interactive,
                    &mut session_events,
                    &mut trace,
                );
            },
        );
        (session_events, output)
    }

    /// A real pointer press and release at a source-plane point.
    fn click(&mut self, x: f32, y: f32) -> egui::FullOutput {
        let pos = egui::pos2(x, y);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]).1
    }
}

pub(super) const NAME_FIELD_CENTRE: (f32, f32) = (223.0 + 101.0, 562.0 + 10.0);
pub(super) const ACCOUNT_FIELD_CENTRE: (f32, f32) = (343.0 + 77.0, 244.0 + 10.0);

#[test]
fn focused_character_name_field_requests_the_ime() {
    // Arrange
    let mut fixture = SessionFixture::new(SessionScreen::CharacterCreate);

    // Act
    let output = fixture.click(NAME_FIELD_CENTRE.0, NAME_FIELD_CENTRE.1);

    // Assert
    assert!(output.platform_output.ime.is_some());
}

#[test]
fn ime_commit_writes_a_chinese_character_name() {
    // Arrange
    let mut fixture = SessionFixture::new(SessionScreen::CharacterCreate);
    fixture.click(NAME_FIELD_CENTRE.0, NAME_FIELD_CENTRE.1);

    // Act
    let (events, _) = fixture.frame(vec![
        egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "yun'you'xia".into(),
            active_range_chars: None,
        }),
        egui::Event::Ime(egui::ImeEvent::Commit("云游侠".into())),
    ]);

    // Assert
    assert_eq!(
        events.last(),
        Some(&SessionEvent::EditCharacterName("云游侠".into()))
    );
}

#[test]
fn pasted_text_reaches_the_character_name_field() {
    // Arrange
    let mut fixture = SessionFixture::new(SessionScreen::CharacterCreate);
    fixture.click(NAME_FIELD_CENTRE.0, NAME_FIELD_CENTRE.1);

    // Act
    let (events, _) = fixture.frame(vec![egui::Event::Paste("剑侠客".into())]);

    // Assert
    assert_eq!(
        events.last(),
        Some(&SessionEvent::EditCharacterName("剑侠客".into()))
    );
}

#[test]
fn login_account_field_keeps_the_ime_closed() {
    // Arrange
    let mut fixture = SessionFixture::new(SessionScreen::Login);

    // Act
    let output = fixture.click(ACCOUNT_FIELD_CENTRE.0, ACCOUNT_FIELD_CENTRE.1);

    // Assert
    assert!(output.platform_output.ime.is_none());
}

#[test]
fn agent_messages_decode_into_egui_ime_text_and_paste_events() {
    // Arrange
    let pairs = [
        ("preedit", "xia"),
        ("commit", "侠"),
        ("text", "云"),
        ("paste", "游"),
    ];

    // Act
    let events: Vec<_> = pairs
        .into_iter()
        .map(|(kind, text)| {
            AgentMessage::decode(kind, text.into()).and_then(AgentMessage::into_egui)
        })
        .collect();

    // Assert
    assert_eq!(
        events,
        vec![
            Some(egui::Event::Ime(egui::ImeEvent::Preedit {
                text: "xia".into(),
                active_range_chars: None,
            })),
            Some(egui::Event::Ime(egui::ImeEvent::Commit("侠".into()))),
            Some(egui::Event::Text("云".into())),
            Some(egui::Event::Paste("游".into())),
        ]
    );
}

#[test]
fn unknown_agent_message_kinds_fail_closed() {
    // Arrange
    let kind = "json";

    // Act
    let message = AgentMessage::decode(kind, "{}".into());

    // Assert
    assert_eq!(message, None);
}

#[test]
fn empty_text_and_paste_messages_produce_no_event() {
    // Arrange
    let messages = [
        AgentMessage::Text(String::new()),
        AgentMessage::Paste(String::new()),
    ];

    // Act
    let events: Vec<_> = messages.into_iter().map(AgentMessage::into_egui).collect();

    // Assert
    assert_eq!(events, vec![None, None]);
}

#[test]
fn inserted_text_covers_typed_committed_and_pasted_text_only() {
    // Arrange
    let events = [
        egui::Event::Text("a".into()),
        egui::Event::Ime(egui::ImeEvent::Commit("云".into())),
        egui::Event::Paste("游".into()),
        egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "xia".into(),
            active_range_chars: None,
        }),
    ];

    // Act
    let inserted: Vec<_> = events.iter().map(inserted_text).collect();

    // Assert
    assert_eq!(inserted, vec![Some("a"), Some("云"), Some("游"), None]);
}

#[test]
fn agent_sits_on_the_caret_in_css_pixels() {
    // Arrange
    let ime = egui::output::IMEOutput {
        rect: egui::Rect::from_min_size(egui::pos2(100.0, 200.0), egui::vec2(80.0, 20.0)),
        cursor_rect: egui::Rect::from_min_size(egui::pos2(110.0, 202.0), egui::vec2(0.0, 16.0)),
        should_interrupt_composition: false,
    };

    // Act
    let rect = agent_rect(Some(&ime), 1.5);

    // Assert
    assert_eq!(rect, Some([165.0, 303.0, 1.0, 24.0]));
}

#[test]
fn closed_ime_has_no_agent_rect() {
    // Arrange
    let ime = None;

    // Act
    let rect = agent_rect(ime, 1.0);

    // Assert
    assert_eq!(rect, None);
}

#[test]
fn shortcut_messages_carry_the_platform_command_modifier() {
    // Arrange
    let cases = [("01001", true, false), ("10000", false, true), ("10001", false, false)];

    // Act
    let modifiers: Vec<_> = cases
        .iter()
        .map(|(flags, _, _)| match AgentMessage::decode("shortcut", format!("{flags}:a")) {
            Some(AgentMessage::Shortcut { key, modifiers }) => {
                assert_eq!(key, egui::Key::A);
                modifiers
            }
            other => panic!("unexpected {other:?}"),
        })
        .collect();

    // Assert
    for ((flags, mac_cmd, ctrl_command), modifiers) in cases.iter().zip(modifiers) {
        assert_eq!(modifiers.mac_cmd, *mac_cmd, "{flags}");
        assert_eq!(modifiers.command, *mac_cmd || *ctrl_command, "{flags}");
    }
}

#[test]
fn malformed_shortcut_messages_fail_closed() {
    // Arrange
    let texts = ["0100:a", "01001:ab", "01001:1", "00001:a", "0x001:a", "01001"];

    // Act
    let messages: Vec<_> = texts
        .iter()
        .map(|text| AgentMessage::decode("shortcut", (*text).into()))
        .collect();

    // Assert
    assert!(messages.iter().all(Option::is_none), "{messages:?}");
}

