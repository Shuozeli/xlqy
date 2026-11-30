//! Pre-game screens beside login: 注册 and 创建角色. The rules (empty
//! account/password, four characters, 2..14 GBK-byte names, source creation
//! values) are the shared session reducer's; the server checks the name's
//! GB2312 byte classes and answers with the source lobby message.

use xlqy_app::{SessionEvent, SessionScreen, SourceArchetype};

use super::{WebClient, WebUiEvent};

impl WebClient {
    /// 注册: the desktop's registration path through the shared reducer;
    /// the web sends `C2sRegister` when the socket opens.
    pub(super) fn submit_registration(&mut self) {
        self.apply(SessionEvent::SubmitRegistration);
        self.register_pending = self.session.screen == SessionScreen::Connecting;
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
