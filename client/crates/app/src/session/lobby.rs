//! 删除角色 and the character-name byte rule of the pre-game screens
//! (CharSelect.cpp:39-43, 282-311; CharCreate.cpp:199-203, 231-246).

use super::{
    update::source_failure_message, SessionEffect, SessionEvent, SessionScreen, SessionState,
};

/// Source InputBox limit of 「输入删除角色名称：」 (CharSelect.cpp:39-43).
pub const DELETE_CHARACTER_NAME_MAX_BYTES: usize = 18;

/// CharCreate.cpp:199-203, 231-246: every byte must be a digit, a letter or
/// part of a double-byte character. An ASCII space or symbol is illegal; the
/// server still checks the double-byte characters it accepts.
pub fn source_legal_name_characters(name: &str) -> bool {
    name.chars()
        .all(|character| !character.is_ascii() || character.is_ascii_alphanumeric())
}

/// The 删除角色 InputBox and the server's answer.
pub(super) fn delete(state: &mut SessionState, event: SessionEvent) -> Vec<SessionEffect> {
    match event {
        SessionEvent::OpenCharacterDelete => {
            if state.screen == SessionScreen::CharacterSelect
                && state.selected_character().is_some()
            {
                state.delete_prompt = Some(String::new());
            }
        }
        SessionEvent::EditDeleteCharacterName(value) => {
            if let Some(prompt) = state.delete_prompt.as_mut() {
                *prompt = xlqy_core::truncate_source_bytes(&value, DELETE_CHARACTER_NAME_MAX_BYTES)
                    .to_owned();
            }
        }
        SessionEvent::CancelCharacterDelete => state.delete_prompt = None,
        SessionEvent::SubmitCharacterDelete => {
            let Some(typed) = state.delete_prompt.take() else {
                return Vec::new();
            };
            if state.screen != SessionScreen::CharacterSelect {
                return Vec::new();
            }
            let Some(name) = state.selected_character().map(|row| row.name.clone()) else {
                return Vec::new();
            };
            if typed != name {
                state.status = xlqy_core::tr!("要删除的角色名称输入错误").into();
                return Vec::new();
            }
            state.status = xlqy_core::tr!("正在删除角色，请稍等……").into();
            return vec![SessionEffect::DeleteCharacter(name)];
        }
        SessionEvent::CharacterDeleteSucceeded(name) => {
            // The source removes the row (CharSelect.cpp:282-287); the
            // selection moves to the nearest remaining row.
            if let Some(index) = state.characters.iter().position(|row| row.name == name) {
                state.characters.remove(index);
                state.selected = state.selected.min(state.characters.len().saturating_sub(1));
                state.page = state.selected / 4;
            }
            state.status.clear();
        }
        SessionEvent::CharacterDeleteFailed(reason) => {
            state.status = source_failure_message(&reason);
        }
        _ => {}
    }
    Vec::new()
}
