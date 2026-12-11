//! Statistics controls do not participate in the assistant action arbiter.
//! Refresh/Clear/file import are available even while stopped or dead in Assistant.cpp.
mod receipts;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod transport_tests;

use crate::assistant::Runtime;
use crate::session::Out;
use crate::world::World;
use xlqy3_shared::{
    assistant_statistics::StoredAssistantStatistics,
    models::{AssistantControlResultKind, AssistantStatistics, C2sMsg, PlayerState, S2cMsg},
};

enum Request<'a> {
    Refresh,
    Clear(u64),
    Import(u64, &'a AssistantStatistics),
}

/// Committed item receipts consumed by one [`drain_receipts`] call.
#[must_use = "a connected owner must deliver the item lines and persist changed statistics"]
pub(crate) struct ReceiptDrain {
    /// The assistant statistics changed and need a snapshot.
    pub statistics_changed: bool,
    /// One `RecvSpcGetItem` line (「你得到了%s，数量：%d」, GameClient
    /// GameMain.cpp:2347-2352) per receipt, in first-receipt order.
    pub item_lines: Vec<S2cMsg>,
}

impl ReceiptDrain {
    /// Write every item line to the owning client.
    pub(crate) async fn deliver(self, writer: &mut Out) -> anyhow::Result<()> {
        for line in self.item_lines {
            writer.push(crate::session::Outgoing::Message(line));
        }
        Ok(())
    }
}

/// Call only after rollback is no longer possible, or before a control command
/// changes whether committed receipts should count as running receipts.
///
/// Every source `NM_SPC_GET_ITEM` grant records a receipt
/// ([`crate::inventory::record_source_item_receipt`]), so this is the single
/// place their system lines are produced: no grant path can skip the line or
/// print it twice.
pub(crate) fn drain_receipts(player: &mut PlayerState, world: &mut World) -> ReceiptDrain {
    let before = player.assistant_profile.statistics.clone();
    let receipts = receipts::drain(player, world);
    ReceiptDrain {
        statistics_changed: before != player.assistant_profile.statistics,
        item_lines: receipts
            .iter()
            .map(|receipt| {
                xlqy3_shared::chat_channel::item_received(&receipt.name, receipt.quantity)
            })
            .collect(),
    }
}

pub(super) fn handle(
    msg: &C2sMsg,
    player: &mut PlayerState,
    runtime: &mut Runtime,
) -> Option<Vec<S2cMsg>> {
    let (request_id, run_id, revision, request) = match msg {
        C2sMsg::AssistantStatisticsRefresh {
            client_request_id,
            run_id,
            expected_runtime_revision,
        } => (
            *client_request_id,
            *run_id,
            *expected_runtime_revision,
            Request::Refresh,
        ),
        C2sMsg::AssistantStatisticsClear {
            client_request_id,
            run_id,
            expected_runtime_revision,
            expected_statistics_sequence,
        } => (
            *client_request_id,
            *run_id,
            *expected_runtime_revision,
            Request::Clear(*expected_statistics_sequence),
        ),
        C2sMsg::AssistantStatisticsImport {
            client_request_id,
            run_id,
            expected_runtime_revision,
            expected_statistics_sequence,
            statistics,
        } => (
            *client_request_id,
            *run_id,
            *expected_runtime_revision,
            Request::Import(*expected_statistics_sequence, statistics),
        ),
        _ => return None,
    };
    let expected_sequence = match &request {
        Request::Refresh => None,
        Request::Clear(sequence) | Request::Import(sequence, _) => Some(*sequence),
    };
    let (kind, reason) = if run_id != runtime.run_id {
        (AssistantControlResultKind::StaleRun, "stale-run")
    } else if revision != runtime.revision {
        (
            AssistantControlResultKind::StaleRevision,
            "stale-runtime-revision",
        )
    } else if expected_sequence.is_some_and(|seq| seq != runtime.presented_statistics().sequence) {
        (
            AssistantControlResultKind::StaleRevision,
            "stale-statistics-sequence",
        )
    } else if runtime.presented_statistics().sequence == u64::MAX {
        // Never acknowledge a mutation for which the client cannot observe a
        // strictly newer publication (including duplicate destructive clears).
        (
            AssistantControlResultKind::CapabilityDenied,
            "statistics-sequence-exhausted",
        )
    } else {
        let accepted = match request {
            Request::Refresh => {
                runtime.refresh_statistics();
                true
            }
            Request::Clear(_) => {
                runtime.clear_statistics_with_baseline(
                    player.progress.exp,
                    i64::from(player.progress.numen),
                );
                true
            }
            Request::Import(_, source) => {
                match source_import(runtime.presented_statistics().sequence + 1, source) {
                    Ok(statistics) => {
                        runtime.restore_statistics(&statistics);
                        runtime.reset_statistics_baseline(
                            player.progress.exp,
                            i64::from(player.progress.numen),
                        );
                        true
                    }
                    Err(()) => false,
                }
            }
        };
        if !accepted {
            (
                AssistantControlResultKind::InvalidConfig,
                "invalid-statistics",
            )
        } else {
            player.assistant_profile.statistics.counters = runtime.export_statistics();
            (AssistantControlResultKind::Accepted, "")
        }
    };
    Some(vec![
        S2cMsg::AssistantControlResult {
            client_request_id: request_id,
            run_id: runtime.run_id,
            runtime_revision: runtime.revision,
            config_revision: player.assistant_profile.config_revision,
            kind,
            reason: reason.to_owned(),
        },
        // Rejections also carry the current cache so the next request can use
        // the current run/revision/statistics generation without clearing it.
        crate::assistant::snapshot(runtime, &player.assistant_profile),
    ])
}

fn source_import(sequence: u64, source: &AssistantStatistics) -> Result<AssistantStatistics, ()> {
    let statistics = AssistantStatistics {
        sequence,
        running_ms: source.running_ms,
        kills: source.kills,
        experience: source.experience,
        numen: source.numen,
        pickup_attempts: source.pickup_attempts,
        gather_attempts: source.gather_attempts,
        mining_attempts: source.mining_attempts,
        skinning_attempts: source.skinning_attempts,
        named_items: source.named_items.clone(),
        named_kills: source.named_kills.clone(),
        named_uses: source.named_uses.clone(),
        ..AssistantStatistics::default()
    };
    if [
        &statistics.named_items,
        &statistics.named_kills,
        &statistics.named_uses,
    ]
    .into_iter()
    .any(|rows| {
        rows.len() > 1024
            || rows.iter().any(|row| {
                row.name.trim() != row.name || row.name.contains(['=', '\r', '\n', '\0'])
            })
    }) {
        return Err(());
    }
    StoredAssistantStatistics {
        counters: statistics.clone(),
        ..Default::default()
    }
    .validate()
    .map_err(|_| ())?;
    Ok(statistics)
}
