//! The saver: the one task that writes what the game queued.
//!
//! The game only sends to it and shares nothing with it, so the game never
//! waits for storage. Everything that was queued while one batch was being
//! written makes the next batch, and a batch is one transaction.
//!
//! Saving fails early. A batch that cannot be written, for whatever reason,
//! ends the saver and with it the server ([`Failure`]): nothing is tried
//! again, nobody is left out, and storage stays at the last batch that was
//! written. Whoever waits for a save hears of it when it is in storage,
//! never earlier.

use std::future::Future;
use std::sync::Arc;

use anyhow::{anyhow, Context, Result};
use tokio::sync::{mpsc, oneshot, watch};

use super::batch::SnapshotBatch;
use super::{SavingRules, SnapshotCommand};

/// Where the batches go. Only the saver has it, and lends it to a thread that
/// may block.
pub(super) trait Storage: Send + 'static {
    /// Write a batch, whole or not at all.
    fn write(&mut self, batch: &SnapshotBatch) -> Result<()>;

    /// Nothing is to be written for a while, or never again.
    fn rest(&mut self);
}

impl Storage for crate::db::SaveFile {
    fn write(&mut self, batch: &SnapshotBatch) -> Result<()> {
        self.write(batch)
    }

    fn rest(&mut self) {
        self.rest();
    }
}

/// Why saving has failed, once it has. The first reason stays.
#[derive(Clone)]
pub(super) struct Failure(Arc<watch::Sender<Option<Arc<str>>>>);

impl Failure {
    pub(super) fn none_yet() -> Self {
        Self(Arc::new(watch::Sender::new(None)))
    }

    pub(super) fn set(&self, error: &anyhow::Error) {
        let first = self.0.send_if_modified(|reason| {
            let first = reason.is_none();
            reason.get_or_insert_with(|| format!("{error:#}").into());
            first
        });
        if first {
            tracing::error!(
                error = %format!("{error:#}"),
                "SAVING FAILED; the server stops and storage stays at the last good save"
            );
        }
    }

    pub(super) fn get(&self) -> Option<Arc<str>> {
        self.0.borrow().clone()
    }

    /// Ends when saving has failed.
    pub(super) async fn wait(&self) -> Arc<str> {
        let mut reason = self.0.subscribe();
        let failed = reason.wait_for(Option::is_some).await;
        let failed = failed.expect("this handle keeps the sender");
        failed.clone().expect("waited for it")
    }
}

/// However the saver ends, unless nobody can queue anything any more: it is
/// a failure.
struct EndsTheServer(Failure);

impl Drop for EndsTheServer {
    fn drop(&mut self) {
        self.0.set(&anyhow!("the saver has ended"));
    }
}

pub(super) struct Saver {
    pub(super) storage: Box<dyn Storage>,
    pub(super) rules: SavingRules,
    pub(super) failure: Failure,
}

impl Saver {
    /// Write until nobody can queue anything any more, or a write fails. A
    /// saver that is cut off before its first step is a failure too, so the
    /// guard is made here and not in that step.
    pub(super) fn run(
        self,
        commands: mpsc::UnboundedReceiver<SnapshotCommand>,
    ) -> impl Future<Output = ()> + Send {
        let guard = EndsTheServer(self.failure.clone());
        self.write_all(commands, guard)
    }

    async fn write_all(
        mut self,
        mut commands: mpsc::UnboundedReceiver<SnapshotCommand>,
        guard: EndsTheServer,
    ) {
        while let Some(command) = self.next(&mut commands).await {
            let mut batch = SnapshotBatch::default();
            let mut waiting = Vec::new();
            batch.absorb(command, &mut waiting);
            while let Ok(command) = commands.try_recv() {
                batch.absorb(command, &mut waiting);
            }
            // The game itself may have found that something is wrong.
            if self.failure.get().is_some() {
                return;
            }
            let batch_is_last = batch.is_last;
            if !batch.is_empty() {
                let written = self.lend(move |storage| storage.write(&batch)).await;
                if let Err(error) = written {
                    self.failure.set(&error);
                    return;
                }
            }
            if batch_is_last {
                self.rest().await;
            }
            for answer in waiting {
                // Whoever asked may be gone.
                let _ = answer.send(());
            }
            if batch_is_last {
                break;
            }
        }
        std::mem::forget(guard);
    }

    /// The next command. Storage rests while none comes for a while.
    async fn next(
        &mut self,
        commands: &mut mpsc::UnboundedReceiver<SnapshotCommand>,
    ) -> Option<SnapshotCommand> {
        let command = async { commands.recv().await };
        match tokio::time::timeout(self.rules.rest_after, command).await {
            Ok(command) => command,
            Err(_nothing_came) => {
                self.rest().await;
                commands.recv().await
            }
        }
    }

    /// Everything is saved already, so what goes wrong here is no failure of
    /// saving; the next write would find it.
    async fn rest(&mut self) {
        let rested = self.lend(|storage| {
            storage.rest();
            Ok(())
        });
        if let Err(error) = rested.await {
            tracing::warn!(error = %format!("{error:#}"), "the save was not closed");
        }
    }

    /// Let `work` have the storage on a thread that may block. One that does
    /// not end in time keeps it, and nothing is written any more.
    async fn lend(
        &mut self,
        work: impl FnOnce(&mut dyn Storage) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        let mut storage = std::mem::replace(&mut self.storage, Box::new(Gone));
        let lent = tokio::task::spawn_blocking(move || {
            let done = work(&mut *storage);
            (storage, done)
        });
        let limit = self.rules.write_limit;
        let (storage, done) = tokio::time::timeout(limit, lent)
            .await
            .with_context(|| format!("a write did not end within {} ms", limit.as_millis()))?
            .context("a write broke off")?;
        self.storage = storage;
        done
    }
}

/// Stands where the storage was that did not come back.
struct Gone;

impl Storage for Gone {
    fn write(&mut self, _: &SnapshotBatch) -> Result<()> {
        Err(anyhow!("the storage did not come back from an earlier write"))
    }

    fn rest(&mut self) {}
}

/// Answered when the saves queued before it are in storage.
pub(super) type Report = oneshot::Sender<()>;
