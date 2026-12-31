//! How long the addresses players log in from are kept
//! (`data/operations/login_addresses.json`). An address nobody has used for
//! that long is deleted when the server starts and then once an hour. The log
//! never names an address: it lives as long as the machine keeps it.

use std::path::Path;
use std::time::Duration;

use anyhow::{ensure, Context, Result};
use serde::Deserialize;

const PATH: &str = "operations/login_addresses.json";
const FORMAT: &str = "xlqy-login-addresses";
const VERSION: u32 = 1;
const DAY_MS: u64 = 24 * 60 * 60 * 1_000;
const EVERY: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct LoginAddressFile {
    format: String,
    version: u32,
    keep_days: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeepAddresses {
    pub(crate) days: u32,
}

impl KeepAddresses {
    pub(crate) fn load(data_root: &Path) -> Result<Self> {
        let path = data_root.join(PATH);
        let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        Self::parse(&bytes).with_context(|| format!("in {}", path.display()))
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let file: LoginAddressFile = serde_json::from_slice(bytes)?;
        ensure!(
            file.format == FORMAT && file.version == VERSION,
            "unknown format {} {}",
            file.format,
            file.version
        );
        ensure!(
            (1..=365).contains(&file.keep_days),
            "keep_days must be 1 to 365, not {}",
            file.keep_days
        );
        Ok(Self {
            days: file.keep_days,
        })
    }

    /// Addresses last used before this moment are deleted.
    fn oldest_kept_ms(self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(u64::from(self.days) * DAY_MS)
    }

    pub(crate) fn forget_old(self, storage_url: &str, now_ms: u64) -> Result<usize> {
        crate::db::forget_login_addresses(storage_url, self.oldest_kept_ms(now_ms))
    }
}

/// Deletes old addresses now and once an hour, off the game thread.
pub(crate) async fn forget_regularly(rules: KeepAddresses, storage_url: String) {
    let mut every = tokio::time::interval(EVERY);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        let storage_url = storage_url.clone();
        let forgotten = tokio::task::spawn_blocking(move || {
            rules.forget_old(&storage_url, crate::db::saved_at_unix_ms())
        })
        .await;
        match forgotten {
            Ok(Ok(0)) => (),
            Ok(Ok(count)) => tracing::info!(count, days = rules.days, "deleted old login addresses"),
            Ok(Err(error)) => tracing::error!(%error, "old login addresses were not deleted"),
            Err(error) => tracing::error!(%error, "old login addresses were not deleted"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped() -> KeepAddresses {
        KeepAddresses::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")).unwrap()
    }

    #[test]
    fn the_shipped_file_keeps_addresses_for_thirty_days() {
        // Act
        let rules = shipped();

        // Assert
        assert_eq!(rules.days, 30);
    }

    #[test]
    fn a_file_that_keeps_addresses_forever_is_refused() {
        // Arrange
        let file = |days: u32| {
            format!(r#"{{"format":"{FORMAT}","version":{VERSION},"keep_days":{days}}}"#)
        };

        // Act
        let refused = [0, 366].map(|days| KeepAddresses::parse(file(days).as_bytes()).is_err());

        // Assert
        assert_eq!(refused, [true, true]);
    }

    #[tokio::test]
    async fn an_address_is_deleted_once_nobody_used_it_for_thirty_days() {
        // Arrange: one address is a day too old, one is a day young enough.
        let directory = std::env::temp_dir().join(format!("xlqy3-ip-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join("save.sqlite3");
        let storage_url = format!("sqlite://{}", file.display());
        crate::db::init_schema(&storage_url).unwrap();
        let connection = rusqlite::Connection::open(&file).unwrap();
        let now = crate::db::saved_at_unix_ms();
        for (address, days) in [("192.0.2.1", 31), ("192.0.2.2", 29)] {
            connection
                .execute(
                    "INSERT INTO account_login_ips
                         (account, ip, first_seen_ms, last_seen_ms, login_count)
                     VALUES ('a', ?1, 0, ?2, 1)",
                    rusqlite::params![address, (now - days * DAY_MS) as i64],
                )
                .unwrap();
        }
        let left = || -> Vec<String> {
            let mut rows = connection
                .prepare("SELECT ip FROM account_login_ips ORDER BY ip")
                .unwrap();
            let rows = rows.query_map([], |row| row.get(0)).unwrap();
            rows.collect::<rusqlite::Result<_>>().unwrap()
        };

        // Act: what the server starts deletes at once.
        let task = tokio::spawn(forget_regularly(shipped(), storage_url));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while left().len() == 2 && std::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        task.abort();

        // Assert
        assert_eq!(left(), ["192.0.2.2"]);
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
