use crate::{proto::wrapper::xlqy3::proto as p, S2cKind};
use xlqy_core::ranking::{RankingCategory, RankingRow};

pub(crate) fn decode(message: Option<p::S2cTopTen<'_>>) -> S2cKind {
    let Some(message) = message else {
        return S2cKind::RankingFailed {
            category: None,
            reason: "missing ranking payload".into(),
        };
    };
    let Some(category) = RankingCategory::from_source(message.category()) else {
        return S2cKind::RankingFailed {
            category: None,
            reason: "unknown ranking category".into(),
        };
    };
    let rows = message
        .rows()
        .map(|rows| {
            rows.iter()
                .map(|row| RankingRow {
                    cells: [row.item0(), row.item1(), row.item2(), row.item3()]
                        .map(|cell| cell.unwrap_or_default().to_owned()),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if let Err(reason) = RankingRow::validate_batch(&rows) {
        return S2cKind::RankingFailed {
            category: Some(category),
            reason: reason.into(),
        };
    }
    S2cKind::RankingList { category, rows }
}
