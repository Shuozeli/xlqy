#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionScreen {
    #[default]
    Login,
    Connecting,
    CharacterSelect,
    CharacterCreate,
    EnteringGame,
    Game,
}

/// A deliberate in-game logout chosen from the source exit popup (Exit.cpp).
/// Both send the source logout and wait for the server to save and close the
/// connection, which must then not trigger the automatic reconnect
/// (SendLogout clears `m_Relogin`, GameMain.cpp:1670-1708).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogoutKind {
    /// 退出游戏: leave the game. The desktop shell closes the application.
    Quit,
    /// 返回登录: save and leave the game, clear remembered login, and return to the login screen.
    ReturnToLogin,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceArchetype {
    #[default]
    WarriorMale,
    WarriorFemale,
    MageMale,
    MageFemale,
    TaoistMale,
    TaoistFemale,
}

impl SourceArchetype {
    pub const ALL: [Self; 6] = [
        Self::WarriorMale,
        Self::WarriorFemale,
        Self::MageMale,
        Self::MageFemale,
        Self::TaoistMale,
        Self::TaoistFemale,
    ];

    /// The archetype of source creation values (0=男/1=女, 0=武士/1=法师/2=道士).
    pub fn from_source_values(gender: u16, profession: u16) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|archetype| archetype.source_values() == (gender, profession))
    }

    pub fn source_values(self) -> (u16, u16) {
        match self {
            Self::WarriorMale => (0, 0),
            Self::WarriorFemale => (1, 0),
            Self::MageMale => (0, 1),
            Self::MageFemale => (1, 1),
            Self::TaoistMale => (0, 2),
            Self::TaoistFemale => (1, 2),
        }
    }

    pub fn asset_key(self) -> &'static str {
        match self {
            Self::WarriorMale => "warrior-male",
            Self::WarriorFemale => "warrior-female",
            Self::MageMale => "mage-male",
            Self::MageFemale => "mage-female",
            Self::TaoistMale => "taoist-male",
            Self::TaoistFemale => "taoist-female",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::WarriorMale => xlqy_core::tr!("武士男"),
            Self::WarriorFemale => xlqy_core::tr!("武士女"),
            Self::MageMale => xlqy_core::tr!("法师男"),
            Self::MageFemale => xlqy_core::tr!("法师女"),
            Self::TaoistMale => xlqy_core::tr!("道士男"),
            Self::TaoistFemale => xlqy_core::tr!("道士女"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyCharacter {
    pub name: String,
    pub level: u8,
    /// Source creation value: 0=武士, 1=法师, 2=道士.
    pub profession: u16,
    /// Source creation value: 0=男, 1=女.
    pub gender: u16,
    pub map: String,
    pub portrait: u8,
}

impl LobbyCharacter {
    pub fn archetype(&self) -> Option<SourceArchetype> {
        SourceArchetype::from_source_values(self.gender, self.profession)
    }
}

/// An opaque resume token. Its `Debug` output never shows the value, so it
/// cannot leak through logs or state dumps.
#[derive(Clone, PartialEq, Eq)]
pub struct ResumeToken(pub String);

impl std::fmt::Debug for ResumeToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ResumeToken(..)")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionState {
    pub screen: SessionScreen,
    pub account: String,
    pub password: String,
    pub remember_account: bool,
    pub characters: Vec<LobbyCharacter>,
    pub page: usize,
    pub selected: usize,
    pub new_character_name: String,
    pub archetype: SourceArchetype,
    /// The 删除角色 InputBox text while it is open on the character-select
    /// screen; `None` when it is closed.
    pub delete_prompt: Option<String>,
    pub status: String,
    /// Character the player entered the game with; reused by the automatic
    /// reconnect so it can select the same character again.
    pub active_character: Option<String>,
    /// Reconnect attempts made since the last unexpected disconnect. Zero
    /// means no automatic reconnect is in progress.
    pub reconnect_attempts: u8,
    /// Quick reconnect attempts left after the server said that it is being
    /// restarted.
    pub restart_retries: u8,
    /// Server-issued token the automatic reconnect logs in with; kept only
    /// in memory and never with the password (see `reconnect`).
    pub resume_token: Option<ResumeToken>,
    /// 记住登录状态 (checked by default): keep the resume token in local
    /// storage so the next game start logs in by itself.
    pub remember_login: bool,
    /// Logging in with a remembered token at game start: enter the
    /// remembered character directly, like a reconnect.
    pub auto_login: bool,
    /// Whether this session has entered the game world and has a live world
    /// on screen to keep underneath the non-blocking reconnect banner.
    pub in_world: bool,
    /// Logout sent and waiting for the server to save and close the session.
    pub pending_logout: Option<LogoutKind>,
    /// The registration form of the login screen.
    pub register: super::RegisterForm,
    /// Desktop-shell play mode; `None` outside the desktop shell.
    pub play_mode: Option<super::PlayMode>,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            screen: SessionScreen::Login,
            account: String::new(),
            password: String::new(),
            // 记住用户名 is checked by default (2026-11-23).
            remember_account: true,
            characters: Vec::new(),
            page: 0,
            selected: 0,
            new_character_name: String::new(),
            archetype: SourceArchetype::WarriorMale,
            delete_prompt: None,
            status: String::new(),
            active_character: None,
            reconnect_attempts: 0,
            restart_retries: 0,
            resume_token: None,
            remember_login: true,
            auto_login: false,
            in_world: false,
            pending_logout: None,
            register: super::RegisterForm::default(),
            play_mode: None,
        }
    }
}

impl SessionState {
    /// A session started from startup credentials. It enters `character`
    /// directly, so an unexpected disconnect reconnects to that character.
    pub fn automatic(account: &str, password: &str, character: &str) -> Self {
        Self {
            screen: SessionScreen::Connecting,
            account: account.to_owned(),
            password: password.to_owned(),
            active_character: Some(character.to_owned()).filter(|name| !name.is_empty()),
            status: xlqy_core::tr!("正在登录服务器，请稍等………").into(),
            ..Self::default()
        }
    }

    /// A game start with a remembered login (记住登录状态): log in with the
    /// stored token and enter `character` without the login screen.
    pub fn remembered_login(account: &str, character: &str, token: ResumeToken) -> Self {
        Self {
            screen: SessionScreen::Connecting,
            account: account.to_owned(),
            active_character: Some(character.to_owned()).filter(|name| !name.is_empty()),
            resume_token: Some(token),
            auto_login: true,
            // Runs like a reconnect: retries with backoff while the server
            // is down and re-enters the character on login.
            reconnect_attempts: 1,
            status: xlqy_core::tr!("正在登录服务器，请稍等………").into(),
            ..Self::default()
        }
    }

    /// The connection a remembered login opens.
    pub fn remembered_login_connect(&self) -> super::SessionEffect {
        super::SessionEffect::Connect {
            account: self.account.clone(),
            password: String::new(),
            remember_account: self.remember_account,
            resume_token: self.resume_token.clone(),
        }
    }

    pub fn selected_character(&self) -> Option<&LobbyCharacter> {
        self.characters.get(self.selected)
    }

    pub fn reconnecting(&self) -> bool {
        self.reconnect_attempts > 0
    }

    /// In the game world, including an automatic reconnect after entering the
    /// world: the world stays on screen under the reconnect banner instead of
    /// returning to pre-game screens. Startup auto-login and lobby reconnects
    /// have no world on screen yet and render the locked session UI instead.
    pub fn in_game_world(&self) -> bool {
        self.screen == SessionScreen::Game || (self.reconnecting() && self.in_world)
    }

    /// True while a login or startup auto-login connection is in flight on the
    /// login screen (the inputs and login buttons must be locked).
    pub fn is_login_connecting(&self) -> bool {
        self.screen == SessionScreen::Connecting
            || (self.screen == SessionScreen::EnteringGame && self.auto_login)
    }

    /// The reconnect message shown over the world while reconnecting.
    pub fn reconnect_message(&self) -> Option<&str> {
        self.reconnecting().then_some(self.status.as_str())
    }
}
