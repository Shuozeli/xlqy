use super::{LobbyCharacter, LogoutKind, PlayMode, RegisterField, ResumeToken, SourceArchetype};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    EditAccount(String),
    EditPassword(String),
    ClearCredentials,
    ToggleRemember,
    /// 记住登录状态 checkbox. Unchecking forgets a remembered login.
    ToggleRememberLogin,
    SubmitLogin,
    SubmitRegistration,
    /// Show the registration form on the login screen, or hide it.
    ShowRegister(bool),
    EditRegister(RegisterField, String),
    SubmitRegister,
    /// The server made the account (`Ok` with its message) or says why not.
    RegisterAnswered(Result<String, String>),
    /// 官网注册 did not open, and why.
    WebsiteNotOpened(String),
    LoginSucceeded(Vec<LobbyCharacter>),
    LoginFailed(String),
    /// The server refused the chosen character. The source client stays on
    /// the character-select screen and shows the message (Main.cpp:387-391).
    CharacterSelectFailed(String),
    SelectCharacter(usize),
    SubmitSelectedCharacter,
    PreviousPage,
    NextPage,
    OpenCharacterCreate,
    ChooseArchetype(SourceArchetype),
    EditCharacterName(String),
    SubmitCharacterCreate,
    CharacterCreateFailed(String),
    CharacterCreateSucceeded(LobbyCharacter),
    /// 删除角色: open the 「输入删除角色名称：」 InputBox for the selected
    /// character (CharSelect.cpp:39-43).
    OpenCharacterDelete,
    EditDeleteCharacterName(String),
    /// 确定 in the InputBox: the typed name must match the selected row
    /// (CharSelect.cpp:296-311).
    SubmitCharacterDelete,
    CancelCharacterDelete,
    /// The server soft-deleted this character.
    CharacterDeleteSucceeded(String),
    CharacterDeleteFailed(String),
    BackToCharacterSelect,
    BackToLogin,
    EnteredGame,
    /// The session was ended deliberately or the document was restored from
    /// the page cache: return to the login screen without reconnecting.
    ConnectionLost,
    /// The live socket closed unexpectedly. In game the source client
    /// reconnects and logs in again with the remembered account, password and
    /// character (GameMain.cpp:2440-2447, Main.cpp:313-392).
    ConnectionInterrupted,
    /// The server closed the socket because it is restarted (停服更新);
    /// `ConnectionInterrupted` follows. It is back in a few seconds.
    ServerRestarting,
    /// The backoff before the next automatic reconnect attempt elapsed.
    ReconnectDue,
    /// The server issued the token the automatic reconnect logs in with.
    ResumeTokenIssued(ResumeToken),
    /// The server closed this session on purpose (`S2cKick`), e.g. a newer
    /// login of the same account from the other client took over. Return to
    /// the login screen with the reason and never reconnect automatically,
    /// or the two clients would keep taking the account from each other.
    Kicked(String),
    /// The player chose a logout in the exit popup and the logout command was
    /// sent. The following connection close ends the session instead of
    /// reconnecting.
    LogoutRequested(LogoutKind),
    /// The server did not close the session within the logout deadline. The
    /// client closes the connection itself (the server saves on close).
    LogoutTimedOut,
    /// The login-screen mode button: relaunch the desktop shell in the other
    /// play mode (单机版 / 联网版).
    SwitchPlayMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEffect {
    /// Open a connection and log in: with `resume_token` when present (an
    /// automatic reconnect), else with the password.
    Connect {
        account: String,
        password: String,
        remember_account: bool,
        resume_token: Option<ResumeToken>,
    },
    Disconnect,
    /// Ask the game server for a new account; it answers with
    /// `SessionEvent::RegisterAnswered`.
    Register {
        account: String,
        qq: String,
        password: String,
    },
    SelectCharacter(String),
    /// Send 删除角色 for this character of the logged-in account.
    DeleteCharacter(String),
    CreateCharacter {
        name: String,
        gender: u16,
        portrait: u16,
        profession: u16,
    },
    /// The 退出游戏 logout finished: close the application window. A plain
    /// browser tab cannot be closed by script and stays on the login screen.
    CloseApp,
    /// Ask the desktop shell to relaunch in this play mode.
    SwitchPlayMode(PlayMode),
    /// 记住登录状态: store this login so the next game start resumes it.
    /// Never carries the password.
    PersistLogin {
        account: String,
        character: String,
        token: ResumeToken,
    },
    /// Delete the stored login; with `revoke`, also tell the server to
    /// forget `token` (`C2sRevokeResume`).
    ForgetLogin {
        token: Option<ResumeToken>,
        revoke: bool,
    },
    /// Deliver `SessionEvent::ReconnectDue` after this delay.
    ScheduleReconnect(std::time::Duration),
    /// A source system message about the session (the reconnect outcome).
    Announce(String),
}
