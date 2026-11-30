use std::sync::{LazyLock, Mutex};
use xlqy_core::{
    ranking::{RankingCategory, RankingEvent, RankingRow},
    UiEvent, WindowId,
};

// Transport callbacks only buffer typed events; no duplicate ranking state.
static INBOX: LazyLock<Mutex<Vec<UiEvent>>> = LazyLock::new(|| Mutex::new(Vec::new()));

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn open() {
    INBOX
        .lock()
        .unwrap()
        .push(UiEvent::OpenWindow(WindowId::TopTen));
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn receive(category: RankingCategory, rows: Vec<RankingRow>) {
    INBOX
        .lock()
        .unwrap()
        .push(UiEvent::Ranking(RankingEvent::Received { category, rows }));
}

pub(crate) fn reset() {
    let mut inbox = INBOX.lock().unwrap();
    inbox.clear();
    inbox.push(UiEvent::Ranking(RankingEvent::Reset));
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn failed(category: Option<RankingCategory>) {
    INBOX
        .lock()
        .unwrap()
        .push(UiEvent::Ranking(RankingEvent::Failed(category)));
}

pub(crate) fn drain() -> Vec<UiEvent> {
    INBOX.lock().unwrap().drain(..).collect()
}
