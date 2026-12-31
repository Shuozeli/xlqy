use xlqy_app::assistant_statistics::{import, request, Authority};
use xlqy_app::StatisticsChange;
use xlqy_core::assistant::statistics::{Action, Snapshot};

pub(crate) fn dispatch(action: Action) {
    let mut status = crate::ASSISTANT_SERVER_VIEW.lock().unwrap();
    let id = crate::runtime::inbox::next_assistant_request_id();
    send_request(&mut status, id, action, crate::net::try_send_bytes);
}

#[cfg(test)]
pub(super) fn send_import(
    status: &mut crate::assistant::AssistantServerStatus,
    id: u64,
    statistics: Snapshot,
    send: impl FnMut(&[u8]) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    let bytes = import_command(status, id, statistics)?;
    send_prepared_import(status, id, &bytes, send)
}

/// Builds the file-import command without changing any state, so a caller can
/// prove the statistics are importable before it applies anything else.
pub(crate) fn import_command(
    status: &crate::assistant::AssistantServerStatus,
    id: u64,
    statistics: Snapshot,
) -> Result<Vec<u8>, &'static str> {
    let authority = Authority {
        synchronized: status.synchronized,
        statistics_ready: status.statistics_ready,
        pending: status.statistics_pending.is_some(),
        run_id: status.run_id,
        runtime_revision: status.runtime_revision,
        statistics_sequence: status.statistics.sequence,
    };
    let Some(command) = import(statistics, id, authority) else {
        return Err("助手统计尚未同步或正在处理其他请求");
    };
    Ok(xlqy_wire::encode_client_command(
        &xlqy_app::ClientCommand::AssistantStatistics(command),
    ))
}

pub(crate) fn send_prepared_import(
    status: &mut crate::assistant::AssistantServerStatus,
    id: u64,
    bytes: &[u8],
    mut send: impl FnMut(&[u8]) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    status.statistics_pending = Some(id);
    status.statistics_change = StatisticsChange::Import;
    status.statistics_request_accepted = false;
    status.statistics_feedback = xlqy_core::tr!("正在导入设置文件中的助手统计").into();
    if send(bytes).is_err() {
        status.statistics_receipt(id, 2, xlqy_core::tr!("连接已断开"));
        return Err("连接已断开");
    }
    Ok(())
}

pub(super) fn send_request(
    status: &mut crate::assistant::AssistantServerStatus,
    id: u64,
    action: Action,
    mut send: impl FnMut(&[u8]) -> Result<(), &'static str>,
) {
    let Some(command) = request(
        action,
        id,
        Authority {
            synchronized: status.synchronized,
            statistics_ready: status.statistics_ready,
            pending: status.statistics_pending.is_some(),
            run_id: status.run_id,
            runtime_revision: status.runtime_revision,
            statistics_sequence: status.statistics.sequence,
        },
    ) else {
        return;
    };
    let bytes =
        xlqy_wire::encode_client_command(&xlqy_app::ClientCommand::AssistantStatistics(command));
    status.statistics_pending = Some(id);
    status.statistics_change = match action {
        Action::Clear => StatisticsChange::Clear,
        Action::Refresh => StatisticsChange::None,
    };
    status.statistics_request_accepted = false;
    status.statistics_feedback.clear();
    if send(&bytes).is_err() {
        status.statistics_receipt(id, 2, xlqy_core::tr!("连接已断开"));
    }
}
