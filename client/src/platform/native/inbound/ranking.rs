//! Typed ranking replies share the same screen event queue as the web adapter.

pub(super) fn receive(
    category: xlqy_core::ranking::RankingCategory,
    rows: Vec<xlqy_core::ranking::RankingRow>,
) {
    crate::ranking_inbox::receive(category, rows);
}

pub(super) fn failed(category: Option<xlqy_core::ranking::RankingCategory>, reason: String) {
    eprintln!("native ranking request failed: {reason}");
    crate::ranking_inbox::failed(category);
}
