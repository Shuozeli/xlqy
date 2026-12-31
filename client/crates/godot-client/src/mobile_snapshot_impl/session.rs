//! Login and the character list.

use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    Input,
};

/// Login and the character list.
pub(super) fn update_session(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let session = input.session;
    let session_fp = hash_of(|h| {
        format!("{:?}", session.screen).hash(h);
        session.is_login_connecting().hash(h);
        session.account.hash(h);
        session.password.len().hash(h);
        session.remember_account.hash(h);
        session.remember_login.hash(h);
        session.status.hash(h);
        session.selected.hash(h);
        session.new_character_name.hash(h);
        session.archetype.asset_key().hash(h);
        session.delete_prompt.hash(h);
        session.characters.len().hash(h);
        crate::version_gate::current_state().1.hash(h);
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.session_fp,
        session_fp,
        "session",
        || project_session(session),
    );
}

pub(super) fn project_session(session: &xlqy_app::SessionState) -> Value {
    let screen = match session.screen {
        xlqy_app::SessionScreen::Login => "login",
        xlqy_app::SessionScreen::Connecting => "connecting",
        xlqy_app::SessionScreen::CharacterSelect => "select",
        xlqy_app::SessionScreen::CharacterCreate => "create",
        xlqy_app::SessionScreen::EnteringGame => {
            if session.auto_login {
                "connecting"
            } else {
                "entering"
            }
        }
        xlqy_app::SessionScreen::Game => "game",
    };
    let characters: Vec<Value> = session
        .characters
        .iter()
        .enumerate()
        .map(|(idx, ch)| {
            let arch = ch
                .archetype()
                .map(|a| a.asset_key())
                .unwrap_or("warrior-male");
            let sect = match ch.profession {
                0 => "释家·武士",
                1 => "儒家·法师",
                2 => "道家·道士",
                _ => "江湖侠客",
            };
            let gender = if ch.gender == 1 { "女" } else { "男" };
            json!({
                "index": idx,
                "name": ch.name,
                "level": ch.level,
                "profession": ch.profession,
                "sectLabel": sect,
                "gender": ch.gender,
                "genderLabel": gender,
                "map": ch.map,
                "portrait": ch.portrait,
                "archetype": arch,
            })
        })
        .collect();

    let offline = crate::offline::view();
    crate::version_gate::observe_status(&session.status);
    let (vg_state, _vg_seq, vg_reason) = crate::version_gate::current_state();

    json!({
        "screen": screen,
        "versionGate": crate::version_gate::state_label(vg_state),
        "outdatedReason": vg_reason,
        "loginVersion": xlqy_wire::LOGIN_VERSION,
        "busy": session.is_login_connecting() || session.screen == xlqy_app::SessionScreen::EnteringGame,
        "account": session.account,
        "password": session.password,
        "rememberAccount": session.remember_account,
        "rememberLogin": session.remember_login,
        "status": session.status,
        "register": crate::account_service::view(session),
        "selected": session.selected,
        "newCharacterName": session.new_character_name,
        "archetype": session.archetype.asset_key(),
        "deletePrompt": session.delete_prompt,
        "characters": characters,
        // 联网版 / 单机版 (docs/mobile-redesign.md §15).
        "playMode": session.play_mode.map(|mode| mode.key()).unwrap_or(""),
        "offline": {
            "available": crate::offline::available(),
            "phase": offline.phase.as_str(),
            "percent": offline.percent,
            "error": offline.error,
        },
    })
}
