use super::{RankingCategory, RankingRow};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RankingEvent {
    SelectCategory(RankingCategory),
    SelectRow(usize),
    ScrollCategories(usize),
    ScrollRows(usize),
    Received {
        category: RankingCategory,
        rows: Vec<RankingRow>,
    },
    Failed(Option<RankingCategory>),
    Reset,
}
