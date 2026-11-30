use std::sync::{LazyLock, Mutex};
use xlqy_core::{UiEvent, WindowId};

// Callback queue only. The existing UI reducer remains the sole window owner.
static WINDOWS: LazyLock<Mutex<Vec<WindowId>>> = LazyLock::new(|| Mutex::new(Vec::new()));

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn receive(shop: &xlqy_core::ShopSnap) {
    WINDOWS
        .lock()
        .unwrap()
        .extend_from_slice(xlqy_core::catalogue_windows(shop));
}

pub(crate) fn drain() -> Vec<UiEvent> {
    WINDOWS
        .lock()
        .unwrap()
        .drain(..)
        .map(UiEvent::OpenWindow)
        .collect()
}
