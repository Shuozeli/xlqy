//! 教程: which page of the website's guide belongs to which window.
//!
//! `links.tsv` is the one table (topic, page, heading). Desktop, web and
//! phone all ask here, and `site/build.py` checks the same file against the
//! website it builds. The address is always [`GUIDE_BASE`] and one row of the
//! table: nothing the server or a player sends can become a link.

mod desktop;
#[cfg(not(target_arch = "wasm32"))]
mod network;
mod opening;
mod phone;
mod topic;

#[cfg(test)]
mod tests;

pub use desktop::{topic_of_activity, topic_of_daily, topic_of_forge, topic_of_workshop};
#[cfg(not(target_arch = "wasm32"))]
pub use network::website_in_reach;
pub use opening::{notice, page_notice, Opening};
pub use phone::topic_of_sheet;
pub use topic::GuideTopic;

/// The guide on the public website.
pub const GUIDE_BASE: &str = "https://xlqy.koevol.com/guide/";

/// Registering on the public website; the only page outside the guide.
pub const ACCOUNT_PAGE: &str = "https://xlqy.koevol.com/account/";

/// A page of the website that the game may open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebsitePage {
    Guide(GuideTopic),
    Account,
}

impl WebsitePage {
    pub fn url(self) -> String {
        match self {
            Self::Guide(topic) => url(topic),
            Self::Account => ACCOUNT_PAGE.into(),
        }
    }
}

const LINKS: &str = include_str!("links.tsv");

/// Page and heading id of `topic`.
fn place(topic: GuideTopic) -> Option<(&'static str, &'static str)> {
    rows().find(|(id, ..)| *id == topic.id()).map(|(_, page, anchor)| (page, anchor))
}

fn rows() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    LINKS.lines().filter(|line| !line.starts_with('#')).filter_map(|line| {
        let mut cells = line.split('\t');
        Some((cells.next()?, cells.next()?, cells.next().unwrap_or_default()))
    })
}

/// The address of `topic`, in ASCII so that every system takes it as it is.
pub fn url(topic: GuideTopic) -> String {
    let Some((page, anchor)) = place(topic) else {
        return GUIDE_BASE.into();
    };
    let mut url = format!("{GUIDE_BASE}{page}/");
    if !anchor.is_empty() {
        url.push('#');
        for byte in anchor.bytes() {
            if byte.is_ascii_alphanumeric() || b"-_".contains(&byte) {
                url.push(byte.into());
            } else {
                url.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    url
}
