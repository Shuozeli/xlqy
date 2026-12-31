//! `data/operations/workers.json`: the threads for heavy computing.

use std::path::Path;
use std::time::Duration;

use anyhow::{ensure, Context, Result};
use serde::Deserialize;

const PATH: &str = "operations/workers.json";
const FORMAT: &str = "xlqy-workers";
const VERSION: u32 = 1;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkersFile {
    format: String,
    version: u32,
    threads: usize,
    queue: usize,
    client_queue: usize,
    client_queue_per_player: usize,
    give_up_after_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkerRules {
    pub(crate) threads: usize,
    /// Jobs that may wait; one more is refused.
    pub(crate) queue: usize,
    /// How many of them clients may have asked for, all together and each:
    /// the game's own jobs always find room.
    pub(crate) client_queue: usize,
    pub(crate) client_queue_per_player: usize,
    /// Whoever asked goes on without a result after this time.
    pub(crate) give_up_after: Duration,
}

impl Default for WorkerRules {
    /// For worlds built without a data folder (tests).
    fn default() -> Self {
        Self {
            threads: 2,
            queue: 4096,
            client_queue: 256,
            client_queue_per_player: 8,
            give_up_after: Duration::from_secs(2),
        }
    }
}

impl WorkerRules {
    pub(crate) fn load(data_root: &Path) -> Result<Self> {
        let path = data_root.join(PATH);
        let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        Self::parse(&bytes).with_context(|| format!("in {}", path.display()))
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let file: WorkersFile = serde_json::from_slice(bytes)?;
        ensure!(
            file.format == FORMAT && file.version == VERSION,
            "unknown format {} {}",
            file.format,
            file.version
        );
        ensure!(
            (1..=64).contains(&file.threads),
            "threads must be 1 to 64, not {}",
            file.threads
        );
        ensure!(
            (1..file.queue).contains(&file.client_queue),
            "client_queue must be above 0 and below queue"
        );
        ensure!(
            (1..=file.client_queue).contains(&file.client_queue_per_player),
            "client_queue_per_player must be 1 to client_queue"
        );
        ensure!(
            file.give_up_after_ms > 0,
            "give_up_after_ms must be above 0"
        );
        Ok(Self {
            threads: file.threads,
            queue: file.queue,
            client_queue: file.client_queue,
            client_queue_per_player: file.client_queue_per_player,
            give_up_after: Duration::from_millis(file.give_up_after_ms),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_file_is_valid() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");

        // Act
        let rules = WorkerRules::load(&data);

        // Assert
        assert!(rules.is_ok(), "{rules:?}");
    }

    #[test]
    fn a_pool_without_threads_or_room_for_the_game_is_refused() {
        // Arrange
        let file = |threads: usize, client_queue: usize| {
            format!(
                r#"{{"format":"xlqy-workers","version":1,"threads":{threads},"queue":8,
                    "client_queue":{client_queue},"client_queue_per_player":1,
                    "give_up_after_ms":1}}"#
            )
        };

        // Act
        let [good, no_threads, no_room] = [(1, 4), (0, 4), (1, 8)]
            .map(|(threads, clients)| WorkerRules::parse(file(threads, clients).as_bytes()));

        // Assert
        assert!(good.is_ok(), "{good:?}");
        assert!(no_threads.is_err() && no_room.is_err());
    }
}
