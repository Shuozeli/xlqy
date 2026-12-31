//! Chinese input from the window system to the player's text: winit's `Ime`
//! events (as bevy_winit forwards them) go through bevy_egui's own systems
//! into the real character-name field, the way the native desktop build
//! works. What no test shows is the system's candidate window and how each
//! input method splits its events (docs/design/native-desktop.md).

use super::tests::{ACCOUNT_FIELD_CENTRE, NAME_FIELD_CENTRE};
use super::*;
use crate::screen_ui::root::SourcePlane;
use bevy::input::mouse::MouseButtonInput;
use bevy::input::{ButtonState, InputPlugin};
use bevy::window::{Ime, PrimaryWindow, WindowPlugin, WindowResolution};
use bevy_egui::{EguiContexts, EguiGlobalSettings, EguiOutput, EguiPlugin};
use bevy_egui::{EguiPrimaryContextPass, PrimaryEguiContext};
use xlqy_app::{SessionEvent, SessionScreen, SessionState};
use xlqy_testkit::UiRenderTree;

#[derive(Resource)]
struct Session(SessionState);

struct Game {
    app: App,
    window: Entity,
}

impl Game {
    fn new(screen: SessionScreen) -> Self {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            InputPlugin,
            WindowPlugin {
                primary_window: None,
                ..default()
            },
        ))
        .init_asset::<Image>()
        .init_asset::<Shader>()
        .add_plugins(EguiPlugin::default())
        .insert_resource(EguiGlobalSettings {
            auto_create_primary_context: false,
            ..default()
        })
        .insert_resource(Session(SessionState {
            screen,
            ..default()
        }))
        .add_systems(EguiPrimaryContextPass, draw_session);
        let window = app
            .world_mut()
            .spawn((
                Window {
                    resolution: WindowResolution::new(800, 600),
                    ..default()
                },
                PrimaryWindow,
            ))
            .id();
        app.world_mut().spawn((Camera2d, PrimaryEguiContext));
        app.finish();
        app.cleanup();
        let mut game = Self { app, window };
        game.frames(3);
        game
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.app.update();
        }
    }

    /// The player clicks a field: pointer motion, press, release.
    fn click(&mut self, (x, y): (f32, f32)) {
        let window = self.window;
        self.app.world_mut().write_message(CursorMoved {
            window,
            position: Vec2::new(x, y),
            delta: None,
        });
        self.frames(1);
        for state in [ButtonState::Pressed, ButtonState::Released] {
            self.app.world_mut().write_message(MouseButtonInput {
                button: MouseButton::Left,
                state,
                window,
            });
            self.frames(1);
        }
        self.frames(1);
    }

    fn ime(&mut self, event: impl FnOnce(Entity) -> Ime) {
        let event = event(self.window);
        self.app.world_mut().write_message(event);
        self.frames(1);
    }

    fn preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        self.ime(|window| Ime::Preedit {
            window,
            value: text.into(),
            cursor,
        });
    }

    fn commit(&mut self, text: &str) {
        // winit clears the composition before it commits.
        self.preedit("", None);
        self.ime(|window| Ime::Commit {
            window,
            value: text.into(),
        });
    }

    fn name(&self) -> String {
        self.app
            .world()
            .resource::<Session>()
            .0
            .new_character_name
            .clone()
    }

    /// What `process_ime_system` passes on as `Window::set_ime_allowed`.
    fn input_method_open(&mut self) -> bool {
        let mut outputs = self.app.world_mut().query::<&EguiOutput>();
        let output = outputs.single(self.app.world()).unwrap();
        output.platform_output.ime.is_some()
    }
}

fn draw_session(mut contexts: EguiContexts, mut session: ResMut<Session>, mut fonts: Local<bool>) {
    let context = contexts.ctx_mut().unwrap();
    if !std::mem::replace(&mut *fonts, true) {
        context.set_fonts(crate::screen_ui::fonts::definitions());
        return;
    }
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let (mut interactive, mut events) = (Vec::new(), Vec::new());
    crate::screen_ui::session::draw(
        context,
        SourcePlane::from_viewport(bounds),
        &session.0,
        &mut interactive,
        &mut events,
        &mut UiRenderTree::default(),
    );
    for event in events {
        if let SessionEvent::EditCharacterName(name) = event {
            session.0.new_character_name = name;
        }
    }
}

#[test]
fn a_pinyin_composition_becomes_the_chosen_characters() {
    // Arrange
    let mut game = Game::new(SessionScreen::CharacterCreate);
    game.click(NAME_FIELD_CENTRE);

    // Act
    game.ime(|window| Ime::Enabled { window });
    for typed in ["y", "yun", "yun you", "yun you xia"] {
        game.preedit(typed, Some((typed.len(), typed.len())));
    }
    game.commit("云游侠");
    game.frames(1);

    // Assert
    assert_eq!(game.name(), "云游侠");
}

#[test]
fn a_second_composition_continues_after_the_first() {
    // Arrange
    let mut game = Game::new(SessionScreen::CharacterCreate);
    game.click(NAME_FIELD_CENTRE);
    game.commit("云");

    // Act: half-converted text; winit counts its cursor in bytes.
    game.preedit("游xia", Some((3, 6)));
    game.commit("游侠");
    game.frames(1);

    // Assert
    assert_eq!(game.name(), "云游侠");
}

#[test]
fn a_cancelled_composition_leaves_the_text_alone() {
    // Arrange
    let mut game = Game::new(SessionScreen::CharacterCreate);
    game.click(NAME_FIELD_CENTRE);
    game.commit("云");

    // Act
    game.preedit("xia", Some((3, 3)));
    game.preedit("", None);
    game.ime(|window| Ime::Disabled { window });

    // Assert
    assert_eq!(game.name(), "云");
}

#[test]
fn the_input_method_opens_for_names_and_stays_closed_for_the_account() {
    // Arrange
    let mut creating = Game::new(SessionScreen::CharacterCreate);
    let mut login = Game::new(SessionScreen::Login);

    // Act
    let before = creating.input_method_open();
    creating.click(NAME_FIELD_CENTRE);
    login.click(ACCOUNT_FIELD_CENTRE);

    // Assert
    assert!(!before);
    assert!(creating.input_method_open());
    assert!(!login.input_method_open());
}
