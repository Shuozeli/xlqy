//! 教程 and 官网注册: opens a page of the website outside the game.

use xlqy_core::guide_links::{self, GuideTopic, Opening, WebsitePage};

pub(crate) fn open(topic: GuideTopic) {
    crate::net::guide_page::open(WebsitePage::Guide(topic));
}

pub(crate) fn open_account_page() {
    crate::net::guide_page::open(WebsitePage::Account);
}

/// Tells the player why there is no page: on the login screen, or in the
/// message log of the game.
pub(crate) fn report(page: WebsitePage, opening: Opening) {
    let Some(text) = guide_links::page_notice(page, opening) else {
        return;
    };
    if page == WebsitePage::Account {
        super::inbox::SESSION_INBOX
            .lock()
            .unwrap()
            .push(xlqy_app::SessionEvent::WebsiteNotOpened(text.to_owned()));
    } else if let Some(world) = super::inbox::FBS_WORLD.lock().unwrap().as_mut() {
        xlqy_core::action_feedback::push_system_line(world, text.to_owned());
        super::inbox::FBS_WORLD_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}
