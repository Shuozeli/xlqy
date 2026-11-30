use super::{RankingCategory, RankingRow, RankingState};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankingView {
    pub selected: RankingCategory,
    pub selected_row: Option<usize>,
    pub category_scroll: usize,
    pub row_scroll: usize,
    pub columns: [&'static str; 4],
    pub rows: Vec<RankingRow>,
    pub loading: bool,
}

impl RankingState {
    pub fn view(&self) -> RankingView {
        RankingView {
            selected: self.selected,
            selected_row: self.selected_row,
            category_scroll: self.category_scroll,
            row_scroll: self.row_scroll,
            columns: self.selected.columns(),
            rows: self.rows[self.selected as usize].clone(),
            loading: self.pending[self.selected as usize],
        }
    }
}
