//! Pre-game screens beside login: 注册 and 创建角色. The rules (empty
//! account/password, four characters, 2..14 GBK-byte names, source creation
//! values) are the shared session reducer's; the server checks the name's
//! GB2312 byte classes and answers with the source lobby message.

use xlqy_app::{SessionEvent, SourceArchetype};

use super::{WebClient, WebUiEvent};

impl WebClient {
    /// Build the same registration form as the desktop. Never send a
    /// simulation-only C2sRegister to the game socket.
    pub fn registration_form(&self, qq: String, repeat: String) -> Result<String, String> {
        let form = xlqy_app::RegisterForm {
            account: self.session.account.clone(),
            password: self.session.password.clone(),
            qq,
            password_again: repeat,
            ..Default::default()
        };
        if let Some(reason) = form.mistake(true) {
            return Err(reason.to_owned());
        }
        Ok(xlqy_app::register_request(
            form.account.trim(),
            form.qq.trim(),
            &form.password,
        ))
    }

    /// The shared session event of a 创建角色 intent, if it is one.
    pub(super) fn character_create_event(&self, event: WebUiEvent) -> Option<SessionEvent> {
        let (gender, profession) = self.session.archetype.source_values();
        let choose = |gender, profession| {
            SourceArchetype::from_source_values(gender, profession)
                .map(SessionEvent::ChooseArchetype)
        };
        match event {
            WebUiEvent::OpenCharacterCreate => Some(SessionEvent::OpenCharacterCreate),
            WebUiEvent::ChooseProfession(value) => choose(gender, value),
            WebUiEvent::ChooseGender(value) => choose(value, profession),
            WebUiEvent::EditCharacterName(value) => Some(SessionEvent::EditCharacterName(value)),
            WebUiEvent::SubmitCharacterCreate => Some(SessionEvent::SubmitCharacterCreate),
            WebUiEvent::BackToCharacterSelect => Some(SessionEvent::BackToCharacterSelect),
            _ => None,
        }
    }
}
