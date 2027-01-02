use super::*;

impl V3RuntimeService {
    /// Record completed 0%-tax stall sales volume for the seller and unlock
    /// economic titles (`stall_100m` / `wealth_1b`) when thresholds are reached.
    pub fn record_stall_sale(
        &mut self,
        seller: &mut PlayerState,
        sale_amount: u64,
        now_ms: u64,
    ) -> Vec<TitleUnlockOutcome> {
        self.ensure_player_record(seller);
        if let Some(rec) = self.players.get_mut(&seller.name) {
            rec.titles.progress.stall_sales_total = rec
                .titles
                .progress
                .stall_sales_total
                .saturating_add(sale_amount);
            self.unsaved.record(rec);
        }
        self.sync_player_titles(seller, now_ms)
    }
}
