//! Small rule files under `data/operations` that are read again every few
//! seconds, so that a change counts without a restart.
//!
//! A server does not start with a file it cannot read or whose rules make no
//! sense. A file that breaks later changes nothing: the rules read before
//! stay, and the log says so once.

use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};

use crate::game_thread::GameHandle;
use crate::world::{SharedWorld, World};

const EVERY: Duration = Duration::from_secs(5);

/// Rules that live in such a file.
pub(crate) trait LiveRules: Clone + Debug + PartialEq + Send + Sync + 'static {
    /// The file, from the data folder.
    const PATH: &'static str;
    /// What the log calls them.
    const NAME: &'static str;

    /// Read and check them.
    fn parse(bytes: &[u8]) -> Result<Self>;

    /// Let the game play by them.
    fn install(self, world: &mut World);
}

/// The file with the rules, and what it said last.
pub(crate) struct LiveFile<R> {
    path: PathBuf,
    rules: R,
}

impl<R: LiveRules> LiveFile<R> {
    /// The first read, from the data folder or from the file named `instead`.
    pub(crate) fn open(data_root: &Path, instead: Option<PathBuf>) -> Result<Self> {
        let path = instead.unwrap_or_else(|| data_root.join(R::PATH));
        let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        let rules = R::parse(&bytes).with_context(|| format!("in {}", path.display()))?;
        tracing::info!(?rules, "read the {}", R::NAME);
        Ok(Self { path, rules })
    }

    pub(crate) fn rules(&self) -> &R {
        &self.rules
    }

    /// The rules when the file has new ones. One that cannot be read changes
    /// nothing.
    pub(crate) fn changed(&mut self, read: std::io::Result<Vec<u8>>) -> Result<Option<R>> {
        let rules = R::parse(&read?)?;
        if rules == self.rules {
            return Ok(None);
        }
        self.rules = rules.clone();
        Ok(Some(rules))
    }

    /// Follows the file, off the game thread; only new rules go there.
    pub(crate) async fn follow(mut self, world: SharedWorld, game: GameHandle) {
        let mut every = tokio::time::interval(EVERY);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut failing = false;
        loop {
            every.tick().await;
            let read = tokio::fs::read(&self.path).await;
            match self.changed(read) {
                Ok(Some(rules)) => {
                    tracing::info!(?rules, "the {} changed", R::NAME);
                    let world = world.clone();
                    let installing = async move { rules.install(&mut *world.lease().await) };
                    if let Err(error) = game.run(installing).await {
                        tracing::error!(%error, "the {} did not reach the game", R::NAME);
                    }
                    failing = false;
                }
                Ok(None) => failing = false,
                // Once, not every few seconds.
                Err(error) if !failing => {
                    let rules = &self.rules;
                    tracing::error!(%error, ?rules, "{} not read; the old ones stay", R::NAME);
                    failing = true;
                }
                Err(_) => (),
            }
        }
    }
}
