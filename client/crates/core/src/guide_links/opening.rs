//! What became of a tap on 教程, and what the player is told about it.

use super::WebsitePage;
use crate::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    /// The system's browser, or a new tab, has the page.
    Opened,
    Offline,
    /// The browser keeps the page from opening new tabs.
    Blocked,
    /// No program took the address.
    Failed,
}

/// The line for the player; nothing when the page is there.
pub fn page_notice(page: WebsitePage, opening: Opening) -> Option<&'static str> {
    match (page, opening) {
        (WebsitePage::Guide(_), _) => notice(opening),
        (WebsitePage::Account, Opening::Opened) => None,
        (WebsitePage::Account, Opening::Offline) => Some(tr!("现在没有网络，官网打不开。")),
        (WebsitePage::Account, Opening::Blocked) => {
            Some(tr!("浏览器拦住了官网，请允许本页弹出新标签页。"))
        }
        (WebsitePage::Account, Opening::Failed) => Some(tr!("没能打开浏览器，在这里也能注册。")),
    }
}

/// The line about a tutorial.
pub fn notice(opening: Opening) -> Option<&'static str> {
    match opening {
        Opening::Opened => None,
        Opening::Offline => Some(tr!("现在没有网络，教程打不开，连上网再试。")),
        Opening::Blocked => Some(tr!("浏览器拦住了教程页面，请允许本页弹出新标签页。")),
        Opening::Failed => Some(tr!("没能打开浏览器，教程在官网的「游戏指南」里。")),
    }
}
