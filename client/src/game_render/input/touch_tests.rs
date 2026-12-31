use bevy::input::mouse::MouseButtonInput;
use bevy::input::{ButtonState, InputPlugin};

use super::*;

/// What one frame of the game saw of the pointer.
#[derive(Resource, Default, Clone, Debug, PartialEq)]
struct Seen {
    pressed: bool,
    down: bool,
    cursor: Option<Vec2>,
    window_changed: bool,
}

fn look(
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<Ref<Window>, With<PrimaryWindow>>,
    mut seen: ResMut<Seen>,
) {
    *seen = Seen {
        pressed: mouse.just_pressed(MouseButton::Left),
        down: mouse.pressed(MouseButton::Left),
        cursor: window.cursor_position(),
        window_changed: window.is_changed(),
    };
}

struct Phone {
    app: App,
    window: Entity,
}

impl Phone {
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins((InputPlugin, FingerPlugin))
            .init_resource::<Seen>()
            .add_systems(Update, look);
        let window = Window {
            resolution: (800, 600).into(),
            ..Default::default()
        };
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        app.update();
        Self { app, window }
    }

    fn finger(&mut self, id: u64, phase: TouchPhase, x: f32, y: f32) {
        self.app.world_mut().write_message(TouchInput {
            phase,
            position: Vec2::new(x, y),
            window: self.window,
            force: None,
            id,
        });
    }

    fn mouse(&mut self, state: ButtonState) {
        self.app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Left,
            state,
            window: self.window,
        });
    }

    fn mouse_at(&mut self, x: f32, y: f32) {
        let mut window = self.app.world_mut().get_mut::<Window>(self.window).unwrap();
        window.set_cursor_position(Some(Vec2::new(x, y)));
    }

    fn frame(&mut self) -> Seen {
        self.app.update();
        self.app.world().resource::<Seen>().clone()
    }
}

#[test]
fn a_tap_is_one_click_where_the_finger_was() {
    // Arrange
    let mut phone = Phone::new();
    // Act
    phone.finger(7, TouchPhase::Started, 300.0, 200.0);
    let down = phone.frame();
    phone.finger(7, TouchPhase::Ended, 300.0, 200.0);
    let up = phone.frame();
    let after = phone.frame();
    // Assert
    let at = Some(Vec2::new(300.0, 200.0));
    assert_eq!((down.pressed, down.down, down.cursor), (true, true, at));
    assert_eq!((up.pressed, up.down, up.cursor), (false, false, at));
    assert_eq!((after.pressed, after.cursor), (false, None));
}

#[test]
fn a_tap_within_one_frame_still_clicks() {
    // Arrange
    let mut phone = Phone::new();
    // Act
    phone.finger(7, TouchPhase::Started, 300.0, 200.0);
    phone.finger(7, TouchPhase::Ended, 300.0, 200.0);
    let tap = phone.frame();
    let after = phone.frame();
    // Assert
    assert_eq!((tap.pressed, tap.down), (true, false));
    assert_eq!(tap.cursor, Some(Vec2::new(300.0, 200.0)));
    assert_eq!((after.pressed, after.cursor), (false, None));
}

#[test]
fn a_held_finger_carries_the_cursor_with_the_button_down() {
    // Arrange
    let mut phone = Phone::new();
    phone.finger(7, TouchPhase::Started, 300.0, 200.0);
    phone.frame();
    // Act
    phone.finger(7, TouchPhase::Moved, 500.0, 420.0);
    let moved = phone.frame();
    let still = phone.frame();
    // Assert
    let at = Some(Vec2::new(500.0, 420.0));
    assert_eq!((moved.pressed, moved.down, moved.cursor), (false, true, at));
    assert_eq!((still.pressed, still.down, still.cursor), (false, true, at));
}

#[test]
fn a_second_finger_neither_clicks_nor_moves_the_cursor() {
    // Arrange
    let mut phone = Phone::new();
    phone.finger(7, TouchPhase::Started, 300.0, 200.0);
    phone.frame();
    // Act
    phone.finger(8, TouchPhase::Started, 10.0, 10.0);
    let second = phone.frame();
    phone.finger(8, TouchPhase::Ended, 10.0, 10.0);
    let lifted = phone.frame();
    // Assert
    let at = Some(Vec2::new(300.0, 200.0));
    assert_eq!(
        (second.pressed, second.down, second.cursor),
        (false, true, at)
    );
    assert_eq!((lifted.down, lifted.cursor), (true, at));
}

#[test]
fn a_touch_the_browser_takes_away_lets_go() {
    // Arrange
    let mut phone = Phone::new();
    phone.finger(7, TouchPhase::Started, 300.0, 200.0);
    phone.frame();
    // Act
    phone.finger(7, TouchPhase::Canceled, 300.0, 200.0);
    let canceled = phone.frame();
    // Assert
    assert!(!canceled.down);
}

#[test]
fn a_touch_laptop_forgets_where_its_mouse_was_until_it_is_used() {
    // Arrange
    let mut laptop = Phone::new();
    laptop.mouse_at(640.0, 480.0);
    laptop.frame();
    // Act
    laptop.finger(7, TouchPhase::Started, 300.0, 200.0);
    laptop.finger(7, TouchPhase::Ended, 300.0, 200.0);
    laptop.frame();
    let after = laptop.frame();
    // winit tells the place with every press.
    laptop.mouse_at(640.0, 480.0);
    laptop.mouse(ButtonState::Pressed);
    let click = laptop.frame();
    // Assert
    assert_eq!(after.cursor, None);
    assert_eq!(
        (click.pressed, click.cursor),
        (true, Some(Vec2::new(640.0, 480.0)))
    );
}

#[test]
fn a_mouse_click_right_after_a_touch_keeps_its_place() {
    // Arrange
    let mut laptop = Phone::new();
    laptop.finger(7, TouchPhase::Started, 300.0, 200.0);
    laptop.finger(7, TouchPhase::Ended, 300.0, 200.0);
    laptop.frame();
    // Act
    laptop.mouse_at(640.0, 480.0);
    laptop.mouse(ButtonState::Pressed);
    let click = laptop.frame();
    // Assert
    assert_eq!(
        (click.pressed, click.cursor),
        (true, Some(Vec2::new(640.0, 480.0)))
    );
}

#[test]
fn the_mouse_alone_is_left_as_it_is() {
    // Arrange
    let mut desk = Phone::new();
    desk.mouse_at(640.0, 480.0);
    desk.frame();
    // Act
    desk.mouse(ButtonState::Pressed);
    let press = desk.frame();
    let hold = desk.frame();
    desk.mouse(ButtonState::Released);
    let release = desk.frame();
    // Assert
    let at = Some(Vec2::new(640.0, 480.0));
    assert_eq!((press.pressed, press.down, press.cursor), (true, true, at));
    assert_eq!((hold.pressed, hold.down, hold.cursor), (false, true, at));
    assert_eq!((release.down, release.cursor), (false, at));
}

#[test]
fn a_finger_never_asks_winit_to_move_the_cursor() {
    // Arrange
    let mut phone = Phone::new();
    phone.frame();
    // Act
    phone.finger(7, TouchPhase::Started, 300.0, 200.0);
    let down = phone.frame();
    phone.finger(7, TouchPhase::Ended, 300.0, 200.0);
    let up = phone.frame();
    let after = phone.frame();
    // Assert
    assert!(!down.window_changed && !up.window_changed && !after.window_changed);
}
