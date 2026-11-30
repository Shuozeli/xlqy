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
