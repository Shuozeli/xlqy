use super::{Decision, Notice, Observation, Source};

pub fn transition(previous: Option<Observation>, next: Observation, source: Source) -> Decision {
    if next.running && next.run_id == 0 {
        return Decision::Ignore;
    }
    let Some(previous) = previous else {
        // A delta cannot establish a new session. The transport resets the
        // owner at disconnect/login, then the snapshot establishes its baseline.
        return if source == Source::Snapshot {
            Decision::Apply(None)
        } else {
            Decision::Ignore
        };
    };
    if next.run_id < previous.run_id || next.revision < previous.revision {
        return Decision::Ignore;
    }
    if next.revision == previous.revision
        && (next.run_id != previous.run_id || next.running != previous.running)
    {
        return Decision::Ignore;
    }
    // Server phase/target updates within a run can share the same revision.
    // Do not discard them as duplicates; only lifecycle edges produce a log.
    if matches!(source, Source::Snapshot | Source::ExchangeStart)
        || next.running == previous.running
    {
        Decision::Apply(None)
    } else if next.running {
        Decision::Apply(Some(Notice::Started))
    } else if source == Source::UserStop {
        Decision::Apply(Some(Notice::Stopped))
    } else {
        // Original Run() logs a user toggle. Other paths (e.g. OnSwapItem)
        // can stop silently; do not invent that toggle message for them.
        Decision::Apply(None)
    }
}
