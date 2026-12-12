//! Silent answers to the 活动大使 今日日常 dialogue.
//!
//! The server offers 接取 only as rows of its 今日日常 page (node
//! `ambassador/daily`, choice ids `activity:<key>`) and answers an accept
//! with a text line (node `ambassador/info`) whose 继续 goes back to that
//! page. When the 每日日常 panel asks for the page it marks the world
//! ([`AmbassadorCapture::pending`]); the inbound path then calls
//! [`take_ambassador_step`] after every frame, which reads the offers, picks
//! the requested row, words the panel's notice from what is gone from the
//! page afterwards (a refusal keeps the server's reason) and clears the dialogue so the old choice window never shows. This is the
//! same client-only technique as `equipment_workshop::take_ouyezi_shortcut`;
//! the protocol and the server are unchanged.

use crate::world::WorldSnapshot;

/// The 今日日常 page node id (`rewards::ambassador::NODE_DAILY`).
pub const NODE_DAILY: &str = "ambassador/daily";
/// The result line node id (`rewards::ambassador::NODE_INFO`).
pub const NODE_INFO: &str = "ambassador/info";
/// Choice id prefix of an accept row (`CHOICE_ACTIVITY_PREFIX`).
pub const CHOICE_PREFIX: &str = "activity:";
/// Offer key prefix of a 每日委托 (`afk::activity::COMMISSION_KEY`).
pub const COMMISSION_PREFIX: &str = "commission/";

/// One row the server still lets this character accept today.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DailyOffer {
    /// Offer key after `activity:` (`daily/tower`, `commission/<id>`, ...).
    pub key: String,
    /// The row's title without its 「接取：」 prefix.
    pub title: String,
}

impl DailyOffer {
    pub fn is_commission(&self) -> bool {
        self.key.starts_with(COMMISSION_PREFIX)
    }
}

/// What the panel is waiting for from the 活动大使.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Pending {
    #[default]
    Idle,
    /// Read the offers of the next 今日日常 page and close it.
    Scan,
    /// Accept this offer key from the next 今日日常 page.
    Accept(String),
    /// Accept every offer not tried yet, one page at a time.
    AcceptAll,
    /// An accept was sent; the next result line is the answer. `all`
    /// continues with [`Pending::AcceptAll`] afterwards.
    Result { all: bool },
}

/// The panel's view of the 活动大使 今日日常 page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AmbassadorCapture {
    /// Whether a page has been read since login.
    pub loaded: bool,
    pub offers: Vec<DailyOffer>,
    pub pending: Pending,
    /// Offers already tried by this accept run (a refused one is not retried).
    pub tried: Vec<DailyOffer>,
    /// The server's last result line of this run.
    pub answer: String,
    /// What the last finished run did, for the panel.
    pub notice: String,
}

impl AmbassadorCapture {
    /// The panel asks for a fresh page of offers.
    pub fn request_scan(&mut self) {
        if self.pending == Pending::Idle {
            self.pending = Pending::Scan;
        }
    }

    pub fn request_accept(&mut self, key: &str) {
        self.tried.clear();
        self.pending = Pending::Accept(key.to_owned());
    }

    pub fn request_accept_all(&mut self) {
        self.tried.clear();
        self.pending = Pending::AcceptAll;
    }

    fn was_tried(&self, key: &str) -> bool {
        self.tried.iter().any(|offer| offer.key == key)
    }

    /// The run is over: an offer no longer on the page was accepted.
    fn finish(&mut self) {
        let accepted: Vec<&DailyOffer> = self
            .tried
            .iter()
            .filter(|tried| !self.offers.iter().any(|offer| offer.key == tried.key))
            .collect();
        match accepted.as_slice() {
            [] if self.answer.is_empty() => {}
            [] => self.notice = self.answer.clone(),
            [one] => self.notice = crate::tr!("已接取「{}」，完成后自动发奖。", one.title),
            many => self.notice = crate::tr!("已接取{}项日常，完成后自动发奖。", many.len()),
        }
        self.cancel();
    }

    /// The panel closed: stop answering the 活动大使 for it.
    pub fn cancel(&mut self) {
        self.pending = Pending::Idle;
        self.tried.clear();
        self.answer.clear();
    }
}

/// One dialogue answer to send for the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AmbassadorStep {
    pub interaction_id: String,
    pub node_id: String,
    /// `None` = Continue; `Some(choice)` = Choose.
    pub choice_id: Option<String>,
}

/// The title of an accept row label: everything after the first 「：」 or
/// ": " (`接取：每日通天塔`, `Accept: Daily Tower`), else the whole label.
fn offer_title(label: &str) -> String {
    if let Some((_, rest)) = label.split_once('：') {
        return rest.trim().to_owned();
    }
    if let Some((_, rest)) = label.split_once(": ") {
        return rest.trim().to_owned();
    }
    label.trim().to_owned()
}

/// If the panel is waiting for the 活动大使 and `world.convo` is its 今日日常
/// page or a result line, consume it and return the answer to send.
pub fn take_ambassador_step(world: &mut WorldSnapshot) -> Option<AmbassadorStep> {
    let capture = &mut world.daily_offers;
    if capture.pending == Pending::Idle {
        return None;
    }
    let convo = world.convo.as_ref()?;
    if !convo.requires_response {
        return None;
    }
    let step = |choice_id: Option<String>| AmbassadorStep {
        interaction_id: convo.interaction_id.clone(),
        node_id: convo.node_id.clone(),
        choice_id,
    };
    let answer = match convo.node_id.as_str() {
        NODE_DAILY => {
            capture.loaded = true;
            capture.offers = convo
                .choices
                .iter()
                .filter_map(|choice| {
                    choice.id.strip_prefix(CHOICE_PREFIX).map(|key| DailyOffer {
                        key: key.to_owned(),
                        title: offer_title(&choice.label),
                    })
                })
                .collect();
            let next = match &capture.pending {
                Pending::Accept(key) => capture
                    .offers
                    .iter()
                    .find(|offer| offer.key == *key)
                    .map(|offer| (offer.clone(), false)),
                Pending::AcceptAll | Pending::Result { all: true } => capture
                    .offers
                    .iter()
                    .find(|offer| !capture.was_tried(&offer.key))
                    .map(|offer| (offer.clone(), true)),
                _ => None,
            };
            match next {
                Some((offer, all)) => {
                    let choice = format!("{CHOICE_PREFIX}{}", offer.key);
                    capture.tried.push(offer);
                    capture.pending = Pending::Result { all };
                    Some(step(Some(choice)))
                }
                None => {
                    if matches!(capture.pending, Pending::Accept(_)) {
                        capture.answer = crate::tr!("这个活动现在不能接取。").to_owned();
                    }
                    capture.finish();
                    None
                }
            }
        }
        NODE_INFO => match capture.pending {
            Pending::Result { all } => {
                capture.answer = convo.text.trim().to_owned();
                capture.pending = if all { Pending::AcceptAll } else { Pending::Scan };
                Some(step(None))
            }
            _ => return None,
        },
        _ => return None,
    };
    // The page (or its result line) belongs to the panel: no choice window.
    world.convo = None;
    answer
}
