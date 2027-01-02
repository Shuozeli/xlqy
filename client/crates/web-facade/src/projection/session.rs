use xlqy_app::SessionScreen;

use super::{project_sheet_localized, AppView, CharacterRowView, ScreenView};
use crate::WebClient;

fn screen(value: SessionScreen) -> ScreenView {
    match value {
        SessionScreen::Login => ScreenView::Login,
        SessionScreen::Connecting => ScreenView::Connecting,
        SessionScreen::CharacterSelect => ScreenView::CharacterSelect,
        SessionScreen::CharacterCreate => ScreenView::CharacterCreate,
        SessionScreen::EnteringGame => ScreenView::EnteringGame,
        SessionScreen::Game => ScreenView::InWorld,
    }
}

/// The whole page projection of `client`.
pub fn project_app(client: &WebClient) -> AppView {
    let session = client.session();
    let characters = session
        .characters
        .iter()
        .map(|character| CharacterRowView {
            name: character.name.clone(),
            level: u32::from(character.level),
            archetype: character
                .archetype()
                .map_or(xlqy_core::tr!("未知"), |archetype| archetype.label())
                .to_owned(),
            map: character.map.clone(),
        })
        .collect();
    let in_world = session.screen == SessionScreen::Game;
    AppView {
        screen: screen(session.screen),
        status: session.status.clone(),
        account: session.account.clone(),
        remember_account: session.remember_account,
        remember_login: session.remember_login,
        characters,
        selected: u32::try_from(session.selected).unwrap_or(0),
        can_create_character: session.characters.len() < 4,
        create: (session.screen == SessionScreen::CharacterCreate)
            .then(|| super::project_character_create(session)),
        sheet: client
            .world()
            .filter(|_| in_world)
            .map(|world| {
                let mut sheet = project_sheet_localized(world, client.display_names());
                sheet.vault_equipment_count = client
                    .game()
                    .v3
                    .as_ref()
                    .and_then(|live| u32::try_from(live.equips.len()).ok());
                sheet.logout_countdown = client.game().logout_countdown().map_or(0, u32::from);
                sheet
            }),
        play: client
            .world()
            .filter(|_| in_world)
            .map(|world| super::project_play(client, world)),
    }
}
