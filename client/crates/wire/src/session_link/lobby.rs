/// A decoded lobby row as the session model's character.
pub fn app_lobby_character(character: crate::LobbyCharacter) -> xlqy_app::LobbyCharacter {
    xlqy_app::LobbyCharacter {
        name: character.name,
        level: character.level,
        profession: character.profession,
        gender: character.gender,
        map: character.map,
        portrait: character.portrait,
    }
}

/// The lobby request a session effect sends (select, create or delete a
/// character), or `None` for every other effect.
pub fn lobby_frame(effect: &xlqy_app::SessionEffect) -> Option<Vec<u8>> {
    use xlqy_app::SessionEffect;
    match effect {
        SessionEffect::SelectCharacter(name) => Some(crate::encode_select_char(name)),
        SessionEffect::DeleteCharacter(name) => Some(crate::encode_delete_char(name)),
        SessionEffect::CreateCharacter {
            name,
            gender,
            portrait,
            profession,
        } => Some(crate::encode_create_char(
            name,
            *gender,
            *portrait,
            *profession,
        )),
        _ => None,
    }
}
