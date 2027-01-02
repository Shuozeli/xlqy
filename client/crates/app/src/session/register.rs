//! The registration form on the login screen. An account belongs to the game
//! server the client plays on; the platform sends the form there
//! ([`SessionEffect::Register`]) and answers with
//! [`super::SessionEvent::RegisterAnswered`].

use super::{SessionEffect, SessionScreen, SessionState};

/// The rules of `/api/auth/register`, checked here first so that a typing
/// mistake needs no round trip.
const ACCOUNT_LENGTH: std::ops::RangeInclusive<usize> = 3..=30;
const QQ_LENGTH: std::ops::RangeInclusive<usize> = 5..=12;
const PASSWORD_MIN_CHARACTERS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterField {
    Account,
    Qq,
    Password,
    PasswordAgain,
}

/// What the form says about the last attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisterNote {
    pub good: bool,
    pub text: String,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct RegisterForm {
    /// The form is shown instead of the login fields.
    pub open: bool,
    pub account: String,
    pub qq: String,
    pub password: String,
    pub password_again: String,
    /// Sent, and not answered yet.
    pub sending: bool,
    pub note: Option<RegisterNote>,
}

/// Never writes a password.
impl std::fmt::Debug for RegisterForm {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("RegisterForm")
            .field("open", &self.open)
            .field("sending", &self.sending)
            .field("note", &self.note)
            .finish_non_exhaustive()
    }
}

impl RegisterForm {
    pub fn field(&self, field: RegisterField) -> &str {
        match field {
            RegisterField::Account => &self.account,
            RegisterField::Qq => &self.qq,
            RegisterField::Password => &self.password,
            RegisterField::PasswordAgain => &self.password_again,
        }
    }

    fn field_mut(&mut self, field: RegisterField) -> &mut String {
        match field {
            RegisterField::Account => &mut self.account,
            RegisterField::Qq => &mut self.qq,
            RegisterField::Password => &mut self.password,
            RegisterField::PasswordAgain => &mut self.password_again,
        }
    }

    fn say(&mut self, good: bool, text: impl Into<String>) {
        self.note = Some(RegisterNote {
            good,
            text: text.into(),
        });
    }

    /// Why the form cannot be sent as it is.
    pub fn mistake(&self, needs_qq: bool) -> Option<&'static str> {
        let qq = self.qq.trim();
        if !ACCOUNT_LENGTH.contains(&self.account.trim().len()) {
            return Some(xlqy_core::tr!("账号长度需为 3–30 位"));
        }
        let valid_qq = QQ_LENGTH.contains(&qq.len())
            && !qq.starts_with('0')
            && qq.bytes().all(|byte| byte.is_ascii_digit());
        if needs_qq && !valid_qq {
            return Some(xlqy_core::tr!(
                "请填写正确的 QQ 号（5–12 位纯数字，不能以 0 开头）"
            ));
        }
        if self.password.chars().count() < PASSWORD_MIN_CHARACTERS {
            return Some(xlqy_core::tr!("密码长度需至少 6 位"));
        }
        (self.password != self.password_again).then_some(xlqy_core::tr!("两次输入的密码不一致"))
    }
}

impl SessionState {
    /// The game on the player's own computer (单机版) asks for no QQ number:
    /// nobody but the player ever sees its accounts.
    pub fn registering_needs_qq(&self) -> bool {
        self.play_mode != Some(super::PlayMode::Offline)
    }
}

pub(super) fn show(state: &mut SessionState, open: bool) {
    if state.screen == SessionScreen::Login {
        state.register.open = open;
    }
}

pub(super) fn edit(state: &mut SessionState, field: RegisterField, value: String) {
    if !state.register.sending {
        *state.register.field_mut(field) = value;
    }
}

pub(super) fn submit(state: &mut SessionState) -> Vec<SessionEffect> {
    let needs_qq = state.registering_needs_qq();
    let form = &mut state.register;
    if state.screen != SessionScreen::Login || form.sending {
        return Vec::new();
    }
    if let Some(mistake) = form.mistake(needs_qq) {
        form.say(false, mistake);
        return Vec::new();
    }
    form.sending = true;
    form.say(true, xlqy_core::tr!("正在提交注册…"));
    vec![SessionEffect::Register {
        account: form.account.trim().to_owned(),
        qq: if needs_qq {
            form.qq.trim().to_owned()
        } else {
            String::new()
        },
        password: form.password.clone(),
    }]
}

/// Said on both tabs: the login tab shows the note while it has no status.
pub(super) fn website_not_opened(state: &mut SessionState, reason: String) {
    if state.screen == SessionScreen::Login && !state.register.sending {
        state.status.clear();
        state.register.say(false, reason);
    }
}

/// The server's answer: its message when the account exists now, or why not.
/// A new account is filled into the login fields.
pub(super) fn answered(state: &mut SessionState, answer: Result<String, String>) {
    let form = &mut state.register;
    if !form.sending {
        return;
    }
    form.sending = false;
    match answer {
        Ok(message) => {
            state.account = form.account.trim().to_owned();
            state.password = std::mem::take(&mut form.password);
            state.status.clear();
            form.password_again.clear();
            form.open = false;
            let message = if message.is_empty() {
                xlqy_core::tr!("注册成功！已自动填入账号密码，请点击「登录游戏」").to_owned()
            } else {
                message
            };
            form.say(true, message);
        }
        Err(reason) => form.say(false, reason),
    }
}
