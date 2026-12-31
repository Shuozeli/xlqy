use std::sync::Mutex;

use crate::SESSION_INBOX;

/// Automated runs (`XLQY_TEST_CHAR`): the character to enter with at once.
static AUTO_CHARACTER: Mutex<Option<String>> = Mutex::new(None);

pub(in crate::net) fn begin_connection(auto_character: Option<String>) {
    *AUTO_CHARACTER.lock().unwrap() = auto_character;
    super::world::expect_first_world();
}

/// Session-flow frames (login result, refusals, character creation, kick).
/// The mapping is shared with every client in `xlqy_wire::session_link`.
pub(super) fn dispatch(event: &xlqy_wire::S2cKind) {
    if let xlqy_wire::S2cKind::LoginOk(characters) = event {
        let wanted = AUTO_CHARACTER.lock().unwrap().clone();
        if let Some(wanted) = wanted {
            let names: Vec<&str> = characters.iter().map(|one| one.name.as_str()).collect();
            super::super::send_bytes(&enter_with(&wanted, &names));
            return;
        }
    }
    if let Some(event) = xlqy_wire::session_link::session_event(event) {
        SESSION_INBOX.lock().unwrap().push(event);
    }
}

/// The browser build's rule: the wanted character, else the first one, else
/// create it (男, 释家).
fn enter_with(wanted: &str, existing: &[&str]) -> Vec<u8> {
    match existing.iter().find(|name| **name == wanted).or(existing.first()) {
        Some(name) => xlqy_wire::encode_select_char(name),
        None => xlqy_wire::encode_create_char(wanted, 1, 0, 2),
    }
}

#[cfg(test)]
mod tests {
    use super::enter_with;

    #[test]
    fn an_automated_run_enters_with_its_character_or_creates_it() {
        // Arrange
        let cases: [&[&str]; 3] = [&["甲", "乙"], &["甲"], &[]];

        // Act
        let frames = cases.map(|existing| enter_with("乙", existing));

        // Assert
        assert_eq!(frames[0], xlqy_wire::encode_select_char("乙"));
        assert_eq!(frames[1], xlqy_wire::encode_select_char("甲"));
        assert_eq!(frames[2], xlqy_wire::encode_create_char("乙", 1, 0, 2));
    }
}
