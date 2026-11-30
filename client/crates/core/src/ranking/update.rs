use super::{RankingCategory, RankingRow, RankingState};

impl RankingState {
    /// Return a typed request only when the source category cache is empty.
    pub fn select(&mut self, category: RankingCategory) -> Option<RankingCategory> {
        self.selected = category;
        let index = category as usize;
        self.selected_row = (!self.rows[index].is_empty()).then_some(0);
        self.row_scroll = 0;
        if self.rows[index].is_empty() && !self.pending[index] {
            self.pending[index] = true;
            Some(category)
        } else {
            None
        }
    }

    /// A delayed reply populates its own cache, not whichever tab is visible.
    pub fn receive(
        &mut self,
        category: RankingCategory,
        rows: Vec<RankingRow>,
    ) -> Result<(), &'static str> {
        RankingRow::validate_batch(&rows)?;
        self.rows[category as usize] = rows;
        self.pending[category as usize] = false;
        if category == self.selected {
            self.selected_row = (!self.rows[category as usize].is_empty()).then_some(0);
            self.row_scroll = 0;
        }
        Ok(())
    }

    pub fn failed(&mut self, category: RankingCategory) {
        self.pending[category as usize] = false;
    }

    /// GetTopTenName writes column zero into NameBox, even on the guild tab.
    /// It does not send a whisper, add a friend, or switch chat channels.
    pub fn select_row(&mut self, index: usize) -> Option<String> {
        let name = self.rows[self.selected as usize].get(index)?.cells[0].clone();
        self.selected_row = Some(index);
        Some(name)
    }
}
