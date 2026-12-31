use super::{LogoutKind, SessionEffect, SessionEvent, SessionScreen, SessionState};

/// Source `m_EditBox.m_MaxLength` for a new character name (CharCreate.cpp:100).
pub const CHARACTER_NAME_MAX_BYTES: usize = 14;
/// Source minimum name length (CharCreate.cpp:189-193).
pub const CHARACTER_NAME_MIN_BYTES: usize = 2;
pub use super::reconnect::{
    reconnect_delay, reconnecting_text, RECONNECT_FIRST_DELAY, RECONNECT_MAX_DELAY,
    RESTART_CLOSE_CODE,
};

const CONNECTION_LOST: &str = "连接已断开，请重新登录";

/// Translate the server's internal refusal codes into the messages the
/// original login and game servers sent (LoginMain.cpp:305-363,
/// GameServer GameMain.cpp:1213-1272). Other reasons use the shared Chinese
/// reason table; unknown English codes get its generic Chinese fallback.
pub fn source_failure_message(reason: &str) -> String {
    let reason = reason.trim();
    match reason {
        "Invalid password" | "password-invalid" => xlqy_core::tr!("你要登录的帐号密码有误").into(),
        "account-invalid" => xlqy_core::tr!("你要登录的帐号不合法").into(),
        // The source had no in-client registration; the nearest source text
        // for "this account already belongs to someone" is the password one.
        "account-exists" => xlqy_core::tr!("你要登录的帐号密码有误").into(),
        _ if reason.starts_with("character '") && reason.ends_with("is already online") => {
            "您要登录的帐号已经在线".into()
        }
        _ if reason.starts_with("account '") && reason.ends_with("is already online") => {
            "您要登录的帐号已经在线".into()
        }
        "" => String::new(),
        _ => xlqy_core::action_feedback::rejection_message(reason),
    }
}

pub fn update_session(state: &mut SessionState, event: SessionEvent) -> Vec<SessionEffect> {
    let restarting = matches!(event, SessionEvent::ServerRestarting);
    let effects = update_session_screen(state, event);
    // Back in the game, or no longer trying.
    if !restarting && !state.reconnecting() {
        state.restart_retries = 0;
    }
    // The 删除角色 InputBox belongs to the character-select screen.
    if state.screen != SessionScreen::CharacterSelect {
        state.delete_prompt = None;
    }
    effects
}

fn update_session_screen(state: &mut SessionState, event: SessionEvent) -> Vec<SessionEffect> {
    if matches!(
        event,
        SessionEvent::ConnectionLost | SessionEvent::ConnectionInterrupted
    ) {
        if let Some(kind) = state.pending_logout.take() {
            return finish_logout(state, kind);
        }
    }
    match event {
        SessionEvent::EditAccount(value) => {
            if state.screen == SessionScreen::Login {
                state.account = value;
            }
        }
        SessionEvent::EditPassword(value) => {
            if state.screen == SessionScreen::Login {
                state.password = value;
            }
        }
        SessionEvent::ClearCredentials => {
            if state.screen == SessionScreen::Login {
                state.account.clear();
                state.password.clear();
                state.status.clear();
            }
        }
        SessionEvent::ShowRegister(open) => super::register::show(state, open),
        SessionEvent::EditRegister(field, value) => super::register::edit(state, field, value),
        SessionEvent::SubmitRegister => return super::register::submit(state),
        SessionEvent::RegisterAnswered(answer) => super::register::answered(state, answer),
        SessionEvent::WebsiteNotOpened(reason) => super::register::website_not_opened(state, reason),
        SessionEvent::ToggleRemember => {
            if state.screen == SessionScreen::Login {
                state.remember_account = !state.remember_account;
            }
        }
        SessionEvent::ToggleRememberLogin => {
            if state.screen == SessionScreen::Login {
                state.remember_login = !state.remember_login;
                if !state.remember_login {
                    return vec![super::reconnect::forget(state, true)];
                }
            }
        }
        SessionEvent::SubmitLogin | SessionEvent::SubmitRegistration => {
            if state.screen != SessionScreen::Login {
                return Vec::new();
            }
            if state.account.trim().is_empty() || state.password.is_empty() {
                state.status = xlqy_core::tr!("请输入游戏账号和密码").into();
                return Vec::new();
            }
            state.account = state.account.trim().to_owned();
            state.screen = SessionScreen::Connecting;
            state.status = xlqy_core::tr!("正在登录服务器，请稍等………").into();
            state.reconnect_attempts = 0;
            state.auto_login = false;
            state.in_world = false;
            state.active_character = None;
            state.pending_logout = None;
            state.resume_token = None;
            return vec![connect_effect(state)];
        }
        SessionEvent::LoginSucceeded(characters) => {
            if state.screen != SessionScreen::Connecting {
                return Vec::new();
            }
            state.characters = characters;
            state.page = 0;
            state.selected = 0;
            if state.reconnecting() {
                // Source relogin selects the remembered character again
                // instead of showing the lobby (also a remembered login).
                let remembered = state.active_character.clone().and_then(|name| {
                    state
                        .characters
                        .iter()
                        .position(|character| character.name == name)
                        .map(|index| (index, name))
                });
                if let Some((index, name)) = remembered {
                    state.selected = index;
                    state.page = index / 4;
                    state.screen = SessionScreen::EnteringGame;
                    state.status = super::reconnect::attempt_text(state);
                    return vec![SessionEffect::SelectCharacter(name)];
                }
                state.reconnect_attempts = 0;
                state.auto_login = false;
            }
            state.screen = SessionScreen::CharacterSelect;
            state.status.clear();
        }
        SessionEvent::LoginFailed(reason) => {
            if !matches!(
                state.screen,
                SessionScreen::Connecting | SessionScreen::EnteringGame
            ) && !state.reconnecting()
            {
                return Vec::new();
            }
            if let Some(effects) = super::reconnect::retry_refusal(state, &reason) {
                return effects;
            }
            // KmGameLogin::Show clears the password whenever login reappears
            // (GameLogin.cpp:133). A refused token is forgotten here too.
            let forget = state
                .resume_token
                .is_some()
                .then(|| super::reconnect::forget(state, false));
            state.screen = SessionScreen::Login;
            state.password.clear();
            state.reconnect_attempts = 0;
            state.auto_login = false;
            state.in_world = false;
            state.active_character = None;
            state.status = source_failure_message(&reason);
            return forget.into_iter().collect();
        }
        SessionEvent::CharacterSelectFailed(reason) => {
            if let Some(effects) = super::reconnect::retry_refusal(state, &reason) {
                return effects;
            }
            state.screen = SessionScreen::CharacterSelect;
            state.reconnect_attempts = 0;
            state.active_character = None;
            state.status = source_failure_message(&reason);
        }
        SessionEvent::SelectCharacter(index) => {
            if index < state.characters.len() {
                state.selected = index;
            }
        }
        SessionEvent::SubmitSelectedCharacter => {
            if state.screen != SessionScreen::CharacterSelect {
                return Vec::new();
            }
            if let Some(character) = state.selected_character() {
                if character.archetype().is_none() {
                    state.status = xlqy_core::tr!("角色数据无效，请重新登录").into();
                    return Vec::new();
                }
                let name = character.name.clone();
                state.screen = SessionScreen::EnteringGame;
                state.status = xlqy_core::tr!("正在读取角色数据，请稍等………").into();
                state.active_character = Some(name.clone());
                return vec![SessionEffect::SelectCharacter(name)];
            }
        }
        SessionEvent::PreviousPage => {
            state.page = state.page.saturating_sub(1);
            state.selected = state.page * 4;
        }
        SessionEvent::NextPage => {
            if (state.page + 1) * 4 < state.characters.len() {
                state.page += 1;
                state.selected = state.page * 4;
            }
        }
        SessionEvent::OpenCharacterCreate => {
            // CharSelect.cpp:31 ignores the click silently at four characters.
            if state.characters.len() < 4 {
                state.screen = SessionScreen::CharacterCreate;
                state.new_character_name.clear();
                state.archetype = Default::default();
                state.status.clear();
            }
        }
        SessionEvent::ChooseArchetype(archetype) => state.archetype = archetype,
        SessionEvent::EditCharacterName(value) => {
            state.new_character_name =
                xlqy_core::truncate_source_bytes(&value, CHARACTER_NAME_MAX_BYTES).to_owned()
        }
        SessionEvent::SubmitCharacterCreate => {
            if state.screen != SessionScreen::CharacterCreate {
                return Vec::new();
            }
            // CharCreate.cpp:189-203 checks the name as typed, in this
            // order; a space or symbol is an illegal character, not trimmed.
            let name = state.new_character_name.as_str();
            let bytes = xlqy_core::source_byte_len(name);
            if bytes < CHARACTER_NAME_MIN_BYTES {
                state.status = xlqy_core::tr!("角色名称太短").into();
                return Vec::new();
            }
            if bytes > CHARACTER_NAME_MAX_BYTES {
                state.status = xlqy_core::tr!("角色名称太长").into();
                return Vec::new();
            }
            if !super::lobby::source_legal_name_characters(name) {
                state.status = xlqy_core::tr!("角色名称包含非法字符").into();
                return Vec::new();
            }
            let (gender, profession) = state.archetype.source_values();
            let name = name.to_owned();
            state.screen = SessionScreen::EnteringGame;
            state.status = xlqy_core::tr!("正在创建新的角色，请稍等……").into();
            state.active_character = Some(name.clone());
            return vec![SessionEffect::CreateCharacter {
                name,
                gender,
                portrait: 0,
                profession,
            }];
        }
        SessionEvent::CharacterCreateFailed(reason) => {
            state.screen = SessionScreen::CharacterCreate;
            state.active_character = None;
            state.status = source_failure_message(&reason);
        }
        SessionEvent::CharacterCreateSucceeded(character) => {
            if !state
                .characters
                .iter()
                .any(|existing| existing.name == character.name)
            {
                state.characters.push(character);
            }
            state.screen = SessionScreen::EnteringGame;
        }
        event @ (SessionEvent::OpenCharacterDelete
        | SessionEvent::EditDeleteCharacterName(_)
        | SessionEvent::CancelCharacterDelete
        | SessionEvent::SubmitCharacterDelete
        | SessionEvent::CharacterDeleteSucceeded(_)
        | SessionEvent::CharacterDeleteFailed(_)) => return super::lobby::delete(state, event),
        SessionEvent::BackToCharacterSelect => {
            state.screen = SessionScreen::CharacterSelect;
            state.status.clear();
        }
        SessionEvent::BackToLogin => {
            // Switching account forgets the login here and on the server.
            let forget = super::reconnect::forget(state, true);
            state.screen = SessionScreen::Login;
            state.password.clear();
            state.characters.clear();
            state.status.clear();
            state.reconnect_attempts = 0;
            state.auto_login = false;
            state.in_world = false;
            state.active_character = None;
            state.pending_logout = None;
            return vec![forget, SessionEffect::Disconnect];
        }
        SessionEvent::EnteredGame => {
            if !matches!(
                state.screen,
                SessionScreen::Connecting | SessionScreen::EnteringGame | SessionScreen::Game
            ) {
                return Vec::new();
            }
            state.screen = SessionScreen::Game;
            state.in_world = true;
            return super::reconnect::entered(state);
        }
        SessionEvent::LogoutRequested(kind) => {
            if state.screen == SessionScreen::Game {
                state.pending_logout = Some(kind);
            }
        }
        SessionEvent::LogoutTimedOut => {
            if let Some(kind) = state.pending_logout.take() {
                let mut effects = vec![SessionEffect::Disconnect];
                effects.extend(finish_logout(state, kind));
                return effects;
            }
        }
        SessionEvent::SwitchPlayMode => return super::play_mode::switch_play_mode(state),
        SessionEvent::ConnectionLost => lose_connection(state),
        SessionEvent::ConnectionInterrupted => return super::reconnect::interrupt(state),
        SessionEvent::ServerRestarting => state.restart_retries = super::reconnect::RESTART_RETRIES,
        SessionEvent::ReconnectDue => return super::reconnect::due(state),
        SessionEvent::ResumeTokenIssued(token) => super::reconnect::token_issued(state, token),
        SessionEvent::Kicked(reason) => {
            // The newer login already replaced the token on the server.
            let forget = super::reconnect::forget(state, false);
            state.screen = SessionScreen::Login;
            state.password.clear();
            state.characters.clear();
            state.reconnect_attempts = 0;
            state.auto_login = false;
            state.in_world = false;
            state.active_character = None;
            state.pending_logout = None;
            state.status = match reason.trim() {
                "" => CONNECTION_LOST.into(),
                reason => reason.into(),
            };
            return vec![forget, SessionEffect::Disconnect];
        }
    }
    Vec::new()
}

fn connect_effect(state: &SessionState) -> SessionEffect {
    SessionEffect::Connect {
        account: state.account.clone(),
        password: state.password.clone(),
        remember_account: state.remember_account,
        resume_token: None,
    }
}

/// The server saved the character and closed the session after a deliberate
/// logout: leave the game like the source `LeaveGame` (Main.cpp:436-443,
/// reached from OnSocketClose once `m_Login` is false) without reconnecting.
fn finish_logout(state: &mut SessionState, kind: LogoutKind) -> Vec<SessionEffect> {
    // 退出游戏 keeps the remembered login (here and on the server) so the
    // next start logs straight in; 返回登录 forgets and revokes it so the
    // player stays on the login screen.
    state.auto_login = false;
    state.in_world = false;
    let forget = match kind {
        LogoutKind::Quit => None,
        LogoutKind::ReturnToLogin => Some(super::reconnect::forget(state, true)),
    };
    state.screen = SessionScreen::Login;
    state.password.clear();
    state.characters.clear();
    state.status.clear();
    state.reconnect_attempts = 0;
    state.active_character = None;
    let close = (kind == LogoutKind::Quit).then_some(SessionEffect::CloseApp);
    forget.into_iter().chain(close).collect()
}

pub(super) fn lose_connection(state: &mut SessionState) {
    state.reconnect_attempts = 0;
    state.auto_login = false;
    state.in_world = false;
    state.resume_token = None;
    if state.screen != SessionScreen::Login {
        state.screen = SessionScreen::Login;
        state.password.clear();
        state.status = CONNECTION_LOST.into();
    }
}
