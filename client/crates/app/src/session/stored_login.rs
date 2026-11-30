//! 记住登录状态: the text a device stores for a remembered login.
//!
//! Only the account, the last character and the server-issued resume token,
//! never the password. Shared by the graphical client (browser and Electron
//! `localStorage`) and the text web page.

use super::ResumeToken;

/// One remembered login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredLogin {
    pub account: String,
    pub character: String,
    pub token: ResumeToken,
}

/// `localStorage` key of the remembered login.
pub const STORED_LOGIN_KEY: &str = "xlqy.remembered-login";
const FORMAT: &str = "xlqy-login-v1";

impl StoredLogin {
    /// The stored text: a version line, then one value per line.
    pub fn encode(&self) -> String {
        format!("{FORMAT}\n{}\n{}\n{}", self.account, self.character, self.token.0)
    }

    /// Parse [`StoredLogin::encode`]; an older or damaged value is `None`.
    pub fn decode(text: &str) -> Option<Self> {
        let mut lines = text.split('\n');
        if lines.next()? != FORMAT {
            return None;
        }
        let (account, character, token) = (lines.next()?, lines.next()?, lines.next()?);
        let token_ok = token.len() == 64 && token.bytes().all(|byte| byte.is_ascii_hexdigit());
        (lines.next().is_none() && !account.is_empty() && token_ok).then(|| Self {
            account: account.to_owned(),
            character: character.to_owned(),
            token: ResumeToken(token.to_owned()),
        })
    }

    /// The session a game start with this login runs.
    pub fn session(&self) -> super::SessionState {
        super::SessionState::remembered_login(&self.account, &self.character, self.token.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login() -> StoredLogin {
        StoredLogin {
            account: "player".into(),
            character: "少侠".into(),
            token: ResumeToken("a".repeat(64)),
        }
    }

    #[test]
    fn a_stored_login_round_trips_without_any_password() {
        // Arrange
        let login = login();

        // Act
        let text = login.encode();

        // Assert
        assert_eq!(StoredLogin::decode(&text), Some(login));
        assert_eq!(text.lines().count(), 4, "version, account, character, token");
    }

    #[test]
    fn damaged_or_foreign_values_are_ignored() {
        // Arrange
        let values = [
            "",
            "player",
            "xlqy-login-v0\na\nb\nc",
            "xlqy-login-v1\nplayer\n少侠\nshort",
        ];

        // Act
        let decoded = values.map(StoredLogin::decode);

        // Assert
        assert!(decoded.iter().all(Option::is_none));
    }
}
