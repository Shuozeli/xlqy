//! 教程 in a browser: a new tab, and the game goes on in this one. In
//! Electron the same call reaches `desktop/electron/guide_page.js`, which
//! hands the page to the system's browser.

use xlqy_core::guide_links::{Opening, WebsitePage};

pub fn open(page: WebsitePage) {
    crate::runtime::guide_page::report(page, try_open(&page.url()));
}

fn try_open(url: &str) -> Opening {
    let Some(window) = web_sys::window() else {
        return Opening::Failed;
    };
    if !window.navigator().on_line() {
        return Opening::Offline;
    }
    let tab = window.open_with_url_and_target(url, "_blank");
    // The shell never gives a window back.
    if super::query_param("desktop-shell").as_deref() == Some("electron") {
        return Opening::Opened;
    }
    match tab {
        Ok(Some(tab)) => {
            // The website needs no hold on the game.
            let _ = tab.set_opener(&wasm_bindgen::JsValue::NULL);
            Opening::Opened
        }
        _ => Opening::Blocked,
    }
}
