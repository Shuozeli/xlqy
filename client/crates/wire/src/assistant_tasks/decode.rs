use crate::proto::wrapper::xlqy3::proto as p;
use std::collections::BTreeMap;

pub(crate) fn completion_counts(snapshot: p::S2cTaskSnapshot<'_>) -> BTreeMap<String, u32> {
    snapshot
        .records()
        .map(|records| {
            records
                .iter()
                .filter_map(|record| {
                    record
                        .id()
                        .map(|id| (id.to_owned(), record.completion_count()))
                })
                .collect()
        })
        .unwrap_or_default()
}
