//! The script's pointer and keyboard, given to the engine as a window gives
//! them. The engine has no window here, so no real pointer moves.

use std::sync::mpsc::Receiver;
use std::sync::Mutex;

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::MouseButtonInput;
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::window::{CursorMoved, Ime, PrimaryWindow};
use bevy_egui::input::EguiContextPointerPosition;
use bevy_egui::egui;

use super::remote::Request;
use super::{recording, Picture};

#[derive(Resource)]
pub(super) struct Script(Mutex<Receiver<Request>>);

impl Script {
    pub(super) fn new(commands: Receiver<Request>) -> Self {
        Self(Mutex::new(commands))
    }
}

#[derive(Debug, PartialEq)]
enum Step<'a> {
    Move(f32, f32),
    Button(MouseButton, ButtonState),
    Key(KeyCode, Key, ButtonState),
    Insert(&'a str),
    Shot(&'a str),
    Record(&'a str),
    StopRecording,
    Quit,
}

fn parse(command: &str) -> Option<Step<'_>> {
    let (verb, rest) = command.split_once(' ').unwrap_or((command, ""));
    let state = |verb: &str| {
        if verb.ends_with("down") { ButtonState::Pressed } else { ButtonState::Released }
    };
    Some(match verb {
        "move" => {
            let (x, y) = rest.split_once(' ')?;
            Step::Move(x.parse().ok()?, y.parse().ok()?)
        }
        "down" | "up" => {
            let button = match rest {
                "left" => MouseButton::Left,
                "right" => MouseButton::Right,
                _ => return None,
            };
            Step::Button(button, state(verb))
        }
        "keydown" | "keyup" => {
            let (code, text) = rest.split_once(' ').unwrap_or((rest, ""));
            let (code, key) = key_named(code, text)?;
            Step::Key(code, key, state(verb))
        }
        "insert" if !rest.is_empty() => Step::Insert(rest),
        "shot" if !rest.is_empty() => Step::Shot(rest),
        "rec" if !rest.is_empty() => Step::Record(rest),
        "stoprec" => Step::StopRecording,
        "quit" => Step::Quit,
        _ => return None,
    })
}

/// A key by the name the web gives it (`KeyE`, `Digit1`, `Escape`).
fn key_named(code: &str, text: &str) -> Option<(KeyCode, Key)> {
    const LETTERS: [KeyCode; 26] = [
        KeyCode::KeyA, KeyCode::KeyB, KeyCode::KeyC, KeyCode::KeyD, KeyCode::KeyE, KeyCode::KeyF,
        KeyCode::KeyG, KeyCode::KeyH, KeyCode::KeyI, KeyCode::KeyJ, KeyCode::KeyK, KeyCode::KeyL,
        KeyCode::KeyM, KeyCode::KeyN, KeyCode::KeyO, KeyCode::KeyP, KeyCode::KeyQ, KeyCode::KeyR,
        KeyCode::KeyS, KeyCode::KeyT, KeyCode::KeyU, KeyCode::KeyV, KeyCode::KeyW, KeyCode::KeyX,
        KeyCode::KeyY, KeyCode::KeyZ,
    ];
    const DIGITS: [KeyCode; 10] = [
        KeyCode::Digit0, KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4,
        KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9,
    ];
    let written = |default: &str| {
        Key::Character(if text.is_empty() { default } else { text }.into())
    };
    if let Some(letter) = code.strip_prefix("Key").filter(|rest| rest.len() == 1) {
        let at = letter.bytes().next()?.checked_sub(b'A')?;
        return Some((*LETTERS.get(usize::from(at))?, written(&letter.to_lowercase())));
    }
    if let Some(digit) = code.strip_prefix("Digit").filter(|rest| rest.len() == 1) {
        let at = digit.bytes().next()?.checked_sub(b'0')?;
        return Some((*DIGITS.get(usize::from(at))?, written(digit)));
    }
    Some(match code {
        "Escape" => (KeyCode::Escape, Key::Escape),
        "Enter" => (KeyCode::Enter, Key::Enter),
        "Tab" => (KeyCode::Tab, Key::Tab),
        "Space" => (KeyCode::Space, Key::Space),
        "Backspace" => (KeyCode::Backspace, Key::Backspace),
        "ControlLeft" => (KeyCode::ControlLeft, Key::Control),
        "ShiftLeft" => (KeyCode::ShiftLeft, Key::Shift),
        "AltLeft" => (KeyCode::AltLeft, Key::Alt),
        "ArrowUp" => (KeyCode::ArrowUp, Key::ArrowUp),
        "ArrowDown" => (KeyCode::ArrowDown, Key::ArrowDown),
        "ArrowLeft" => (KeyCode::ArrowLeft, Key::ArrowLeft),
        "ArrowRight" => (KeyCode::ArrowRight, Key::ArrowRight),
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn play(
    mut commands: Commands,
    script: Res<Script>,
    picture: Option<Res<Picture>>,
    mut windows: Query<(Entity, &mut Window), With<PrimaryWindow>>,
    mut pointers: Query<&mut EguiContextPointerPosition>,
    mut moved: MessageWriter<CursorMoved>,
    mut buttons: MessageWriter<MouseButtonInput>,
    mut keys: MessageWriter<KeyboardInput>,
    mut ime: MessageWriter<Ime>,
    mut exit: MessageWriter<AppExit>,
    mut waiting: Local<Option<Request>>,
) {
    let Ok((window, mut described)) = windows.single_mut() else {
        return;
    };
    let received = script.0.lock().unwrap();
    // A press and its release in one frame would not be seen as held, so
    // each command that changes a button or a key has a frame of its own.
    while let Some(Request { command, answer }) = waiting.take().or_else(|| received.try_recv().ok()) {
        let mut ends_frame = false;
        let mut said = String::from("ok");
        match parse(&command) {
            None => said = format!("error: {command}"),
            Some(Step::Move(x, y)) => {
                let position = Vec2::new(x, y);
                described.set_cursor_position(Some(position));
                for mut pointer in &mut pointers {
                    pointer.position = egui::pos2(x, y);
                }
                moved.write(CursorMoved { window, position, delta: None });
            }
            Some(Step::Button(button, state)) => {
                buttons.write(MouseButtonInput { button, state, window });
                ends_frame = true;
            }
            Some(Step::Key(key_code, logical_key, state)) => {
                let text = match (&logical_key, state) {
                    (Key::Character(text), ButtonState::Pressed) => Some(text.clone()),
                    _ => None,
                };
                keys.write(KeyboardInput { key_code, logical_key, state, text, repeat: false, window });
                ends_frame = true;
            }
            Some(Step::Insert(value)) => {
                ime.write(Ime::Commit { window, value: value.to_owned() });
            }
            Some(Step::Shot(path)) => match &picture {
                Some(picture) => {
                    commands
                        .spawn(Screenshot::image(picture.0.clone()))
                        .observe(save_to_disk(path.to_owned()));
                }
                None => said = "error: no picture yet".into(),
            },
            Some(Step::Record(path)) => match &picture {
                Some(picture) => recording::start(&mut commands, picture.0.clone(), path.to_owned()),
                None => said = "error: no picture yet".into(),
            },
            Some(Step::StopRecording) => {
                recording::stop(&mut commands, answer);
                continue;
            }
            Some(Step::Quit) => {
                exit.write(AppExit::Success);
            }
        }
        let _ = answer.send(said);
        if ends_frame {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_becomes_one_step() {
        // Arrange
        let lines = ["move 10.5 20", "down right", "keyup KeyE", "keydown Digit3", "insert 韩闯 二", "down", "dance"];

        // Act
        let steps = lines.map(parse);

        // Assert
        let pressed = ButtonState::Pressed;
        assert_eq!(steps[0], Some(Step::Move(10.5, 20.0)));
        assert_eq!(steps[1], Some(Step::Button(MouseButton::Right, pressed)));
        assert_eq!(steps[2], Some(Step::Key(KeyCode::KeyE, Key::Character("e".into()), ButtonState::Released)));
        assert_eq!(steps[3], Some(Step::Key(KeyCode::Digit3, Key::Character("3".into()), pressed)));
        assert_eq!(steps[4], Some(Step::Insert("韩闯 二")));
        assert_eq!(steps[5..], [None, None]);
    }
}
