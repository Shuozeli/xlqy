//! 问题反馈 (`docs/feedback.md`): a player writes about a bug in the game, and
//! the operator reads it with the place, the version and the graphics card
//! beside it.
//!
//! The game thread checks the limits and hands the text to a worker, which
//! writes it into `feedback.sqlite3` ([`store`]). The player hears that it is
//! kept only when it is.

mod rules;
pub(crate) mod store;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use xlqy3_shared::feedback::{result_frame, FeedbackResult};
use xlqy3_shared::models::PlayerState;

use crate::world::worker_steps::Asker;
use crate::world::{LaterStep, World};
use rules::FeedbackRules;
use store::Report;

const FILE_NAME: &str = "feedback.sqlite3";
/// What a client says about itself is cut there.
const MAX_DETAILS_CHARS: usize = 1_000;

/// Where feedback goes, and who has sent how much today.
#[derive(Default)]
pub(crate) struct FeedbackDesk {
    /// `None` in the game on a player's own computer: nobody would read it.
    open: Option<Open>,
    day: i32,
    /// By account.
    sent: HashMap<String, Sent>,
}

struct Open {
    file: Arc<PathBuf>,
    rules: FeedbackRules,
}

#[derive(Clone, Copy, Default)]
struct Sent {
    today: u32,
    last_ms: u64,
}

impl FeedbackDesk {
    /// Keep feedback beside the save that `storage_url` names.
    pub(crate) fn beside_the_save(data: &Path, storage_url: &str) -> Result<Self> {
        let save = storage_url
            .strip_prefix("sqlite:")
            .context("the save is not a file")?;
        Ok(Self {
            open: Some(Open {
                file: Arc::new(Path::new(save).with_file_name(FILE_NAME)),
                rules: FeedbackRules::load(data)?,
            }),
            ..Self::default()
        })
    }

    /// Count one of `account`, or say why it may not be sent now. The file it
    /// goes to.
    fn admit(&mut self, account: &str, text: &str, now_ms: u64) -> Result<Arc<PathBuf>, FeedbackResult> {
        let open = self.open.as_ref().ok_or(FeedbackResult::SinglePlayer)?;
        if text.is_empty() || text.chars().count() > open.rules.max_chars {
            return Err(FeedbackResult::Unsuitable);
        }
        let day = crate::inventory::source_local_day_at(now_ms);
        if day != self.day {
            self.day = day;
            self.sent.clear();
        }
        let sent = self.sent.entry(account.to_owned()).or_default();
        if sent.today >= open.rules.per_day {
            return Err(FeedbackResult::DailyLimit);
        }
        let gap = u64::try_from(open.rules.gap.as_millis()).unwrap_or(u64::MAX);
        if sent.today > 0 && now_ms.saturating_sub(sent.last_ms) < gap {
            return Err(FeedbackResult::TooSoon);
        }
        *sent = Sent {
            today: sent.today + 1,
            last_ms: now_ms,
        };
        Ok(Arc::clone(&open.file))
    }

    /// One that could not be kept does not count.
    fn give_back(&mut self, account: &str) {
        if let Some(sent) = self.sent.get_mut(account) {
            sent.today = sent.today.saturating_sub(1);
            sent.last_ms = 0;
        }
    }
}

/// `C2sFeedback`: the answer, or `None` when it comes once a worker has
/// written the text.
pub(crate) fn receive(
    world: &mut World,
    player: &PlayerState,
    text: &str,
    details: &str,
) -> Option<Vec<u8>> {
    let account = world.process_player_account(&player.name).map(str::to_owned);
    let session = world.mailboxes.later.address(&player.name);
    let (Some(account), Some(session)) = (account, session) else {
        return Some(result_frame(FeedbackResult::NotStored));
    };
    let now_ms = world.simulation_clock.unix_time_ms();
    let text = text.trim();
    let file = match world.feedback.admit(&account, text, now_ms) {
        Ok(file) => file,
        Err(refusal) => return Some(result_frame(refusal)),
    };
    let report = Report {
        at_ms: now_ms,
        account: account.clone(),
        character: player.name.clone(),
        level: player.level,
        map: player.map.clone(),
        x: player.x,
        y: player.y,
        text: text.to_owned(),
        details: details.chars().take(MAX_DETAILS_CHARS).collect(),
    };
    let job = move || store::add(&file, &report).map_err(|error| format!("{error:#}"));
    let then = move |world: &mut World, answer| {
        let result = match answer {
            Ok(Ok(number)) => {
                tracing::info!(number, "feedback stored");
                FeedbackResult::Stored
            }
            failed => {
                tracing::error!(?failed, "feedback not stored");
                world.feedback.give_back(&account);
                FeedbackResult::NotStored
            }
        };
        let _ = session.send(LaterStep::Frame(result_frame(result)));
    };
    let asker = Asker::Feedback(player.name.clone());
    if let Err((answer, then)) = world.ask_worker(asker, 0, job, then) {
        then(world, answer);
    }
    None
}

#[cfg(test)]
pub(crate) mod tests;
