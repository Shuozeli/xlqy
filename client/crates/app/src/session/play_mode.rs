use super::{SessionEffect, SessionScreen, SessionState};

/// Which game the desktop shell runs: the public online server or the
/// bundled local single-player server. Unknown outside the desktop shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayMode {
    /// 联网版: the public server.
    Online,
    /// 单机版: the local single-player server started by the shell.
    Offline,
}

impl PlayMode {
    pub fn other(self) -> Self {
        match self {
            Self::Online => Self::Offline,
            Self::Offline => Self::Online,
        }
    }

    /// Stable lowercase name shared with the desktop shell protocol.
    pub fn key(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Offline => "offline",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Online => xlqy_core::tr!("联网版"),
            Self::Offline => xlqy_core::tr!("单机版"),
        }
    }
}

/// The login-screen mode button asks the shell to relaunch in the other
/// mode. Ignored when the mode is unknown or the player left the login form.
pub(super) fn switch_play_mode(state: &mut SessionState) -> Vec<SessionEffect> {
    let Some(current) = state.play_mode else {
        return Vec::new();
    };
    if state.screen != SessionScreen::Login {
        return Vec::new();
    }
    let target = current.other();
    state.status = xlqy_core::tr!("正在切换到{}，请稍等………", target.label());
    vec![SessionEffect::SwitchPlayMode(target)]
}
