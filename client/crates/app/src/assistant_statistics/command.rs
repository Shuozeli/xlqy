use xlqy_core::assistant::statistics::Action;
use xlqy_core::assistant::statistics::Snapshot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Refresh {
        client_request_id: u64,
        run_id: u64,
        expected_runtime_revision: u64,
    },
    Clear {
        client_request_id: u64,
        run_id: u64,
        expected_runtime_revision: u64,
        expected_statistics_sequence: u64,
    },
    Import {
        client_request_id: u64,
        run_id: u64,
        expected_runtime_revision: u64,
        expected_statistics_sequence: u64,
        statistics: Snapshot,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Authority {
    pub synchronized: bool,
    pub statistics_ready: bool,
    pub pending: bool,
    pub run_id: u64,
    pub runtime_revision: u64,
    pub statistics_sequence: u64,
}

pub fn import(
    statistics: Snapshot,
    client_request_id: u64,
    authority: Authority,
) -> Option<Command> {
    ready(client_request_id, authority).then_some(Command::Import {
        client_request_id,
        run_id: authority.run_id,
        expected_runtime_revision: authority.runtime_revision,
        expected_statistics_sequence: authority.statistics_sequence,
        statistics,
    })
}

pub fn request(action: Action, client_request_id: u64, authority: Authority) -> Option<Command> {
    if !ready(client_request_id, authority) {
        return None;
    }
    Some(match action {
        Action::Refresh => Command::Refresh {
            client_request_id,
            run_id: authority.run_id,
            expected_runtime_revision: authority.runtime_revision,
        },
        Action::Clear => Command::Clear {
            client_request_id,
            run_id: authority.run_id,
            expected_runtime_revision: authority.runtime_revision,
            expected_statistics_sequence: authority.statistics_sequence,
        },
    })
}

fn ready(client_request_id: u64, authority: Authority) -> bool {
    authority.synchronized
        && authority.statistics_ready
        && !authority.pending
        && client_request_id != 0
}
