//! Login, registration and the character list, before the game starts.

use super::{Context, MobileCmd};

pub(super) fn archetype_from_key(key: &str) -> Option<xlqy_app::SourceArchetype> {
    xlqy_app::SourceArchetype::ALL
        .into_iter()
        .find(|arch| arch.asset_key() == key)
}

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let session_events = &mut *context.session_events;
    match cmd.verb.as_str() {
        "session_account" => {
            session_events.push(xlqy_app::SessionEvent::EditAccount(cmd.arg));
        }
        "session_password" => {
            session_events.push(xlqy_app::SessionEvent::EditPassword(cmd.arg));
        }
        "session_toggle_remember" => {
            session_events.push(xlqy_app::SessionEvent::ToggleRemember);
        }
        "session_toggle_remember_login" => {
            session_events.push(xlqy_app::SessionEvent::ToggleRememberLogin);
        }
        "session_login" => {
            session_events.push(xlqy_app::SessionEvent::SubmitLogin);
        }
        "session_register" => {
            session_events.push(xlqy_app::SessionEvent::ShowRegister(true));
        }
        "session_register_close" => {
            session_events.push(xlqy_app::SessionEvent::ShowRegister(false));
        }
        "session_register_edit" => {
            session_events.extend(crate::account_service::edited(i64::from(cmd.a), cmd.arg));
        }
        "session_register_submit" => {
            session_events.push(xlqy_app::SessionEvent::SubmitRegister);
        }
        "session_clear" => {
            session_events.push(xlqy_app::SessionEvent::ClearCredentials);
        }
        "session_back_login" => {
            session_events.push(xlqy_app::SessionEvent::BackToLogin);
        }
        "set_attack_cycle" => {
            super::attack_cycle::set_enabled(context.state, cmd.a != 0);
        }
        "session_recheck_version" => {
            // A retry from a usable login page must not close the form or
            // start a public-server probe in single-player mode.
            if crate::logic_update::retry()
                && crate::version_gate::current_state().0 == crate::version_gate::STATE_OUTDATED
            {
                crate::version_gate::recheck_probe();
            }
        }
        "session_switch_play_mode" => {
            session_events.push(xlqy_app::SessionEvent::SwitchPlayMode);
        }
        "session_offline_retry" => {
            crate::offline::request_retry();
        }
        "session_select_char" => {
            if let Ok(idx) = usize::try_from(cmd.a) {
                session_events.push(xlqy_app::SessionEvent::SelectCharacter(idx));
            }
        }
        "session_enter_char" => {
            session_events.push(xlqy_app::SessionEvent::SubmitSelectedCharacter);
        }
        "session_open_create" => {
            session_events.push(xlqy_app::SessionEvent::OpenCharacterCreate);
        }
        "session_back_select" => {
            session_events.push(xlqy_app::SessionEvent::BackToCharacterSelect);
        }
        "session_archetype" => {
            if let Some(arch) = archetype_from_key(&cmd.arg) {
                crate::play_sound(&format!(
                    "assets/ui/character-creation/sound/voice-{:03}.wav",
                    xlqy_app::SourceArchetype::ALL
                        .iter()
                        .position(|a| *a == arch)
                        .unwrap_or(0)
                ));
                session_events.push(xlqy_app::SessionEvent::ChooseArchetype(arch));
            }
        }
        "session_hero_voice" => {
            if let Some(arch) = archetype_from_key(&cmd.arg) {
                crate::play_sound(&format!(
                    "assets/ui/character-creation/sound/voice-{:03}.wav",
                    xlqy_app::SourceArchetype::ALL
                        .iter()
                        .position(|a| *a == arch)
                        .unwrap_or(0)
                ));
            }
        }
        "session_char_name" => {
            session_events.push(xlqy_app::SessionEvent::EditCharacterName(cmd.arg));
        }
        "session_create_submit" => {
            session_events.push(xlqy_app::SessionEvent::SubmitCharacterCreate);
        }
        "session_open_delete" => {
            session_events.push(xlqy_app::SessionEvent::OpenCharacterDelete);
        }
        "session_delete_name" => {
            session_events.push(xlqy_app::SessionEvent::EditDeleteCharacterName(cmd.arg));
        }
        "session_delete_submit" => {
            session_events.push(xlqy_app::SessionEvent::SubmitCharacterDelete);
        }
        "session_delete_cancel" => {
            session_events.push(xlqy_app::SessionEvent::CancelCharacterDelete);
        }
        _ => return Some(cmd),
    }
    None
}
