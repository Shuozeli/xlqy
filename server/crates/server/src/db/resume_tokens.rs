//! Durable resume tokens for the automatic reconnect (`resume.fbs`): the
//! engine's token store (`engine_persist::resume_tokens`) on the game's
//! storage file. A client that remembers its login (记住登录状态) logs in
//! with its token after the game or page restarts.

use anyhow::Result;

/// Issue a new token for `account`, revoking its previous one.
pub fn issue(storage_url: &str, account: &str) -> Result<String> {
    engine_persist::resume_tokens::issue(&super::local_sqlite::connect(storage_url)?, account)
}

/// The account `token` resumes, extending its expiry; `None` when it is
/// malformed, unknown, revoked or expired.
pub fn resume(storage_url: &str, token: &str) -> Result<Option<String>> {
    engine_persist::resume_tokens::resume(&super::local_sqlite::connect(storage_url)?, token)
}

/// Revoke the token of `account`, if any.
pub fn revoke(storage_url: &str, account: &str) -> Result<()> {
    engine_persist::resume_tokens::revoke(&super::local_sqlite::connect(storage_url)?, account)
}

/// Revoke exactly `token` (a client forgetting its remembered login). A
/// newer token of the same account, from another device, is untouched.
pub fn revoke_token(storage_url: &str, token: &str) -> Result<()> {
    engine_persist::resume_tokens::revoke_token(&super::local_sqlite::connect(storage_url)?, token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_round_trip_through_the_game_storage_file() {
        // Arrange
        let directory =
            std::env::temp_dir().join(format!("xlqy3-resume-test-{}", uuid::Uuid::new_v4()));
        let url = format!("sqlite://{}", directory.join("save.sqlite3").display());
        crate::db::init_schema(&url).unwrap();
        let token = issue(&url, "resumer").unwrap();

        // Act
        let resumed = resume(&url, &token).unwrap();
        revoke(&url, "resumer").unwrap();
        let revoked = resume(&url, &token).unwrap();

        // Assert
        let _ = std::fs::remove_dir_all(&directory);
        assert_eq!((resumed.as_deref(), revoked), (Some("resumer"), None));
    }
}
