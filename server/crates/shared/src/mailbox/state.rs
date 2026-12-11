use serde::{Deserialize, Serialize};

/// Durable layout version of [`MailboxState`]. The server's save decoder
/// rejects any other value.
pub const SCHEMA_VERSION: u32 = 1;

/// Claimed mails are kept this long after they arrived (30 days), then pruned.
pub const CLAIMED_KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// At most this many mails are kept: beyond it the oldest *claimed* mails go
/// first. Mails with unclaimed attachments are never pruned, so a player
/// never loses a reward; [`MAX_MAILS`] is the hard limit a save may hold.
pub const MAX_KEPT_MAILS: usize = 100;

/// Hard limit of a valid save (unclaimed mails beyond [`MAX_KEPT_MAILS`]).
pub const MAX_MAILS: usize = 1_000;

/// One attachment, the durable twin of the server's `RewardEntry`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MailAttachment {
    /// 元神.
    Numen { amount: i32 },
    /// 仙币.
    Gold { amount: u64 },
    /// 仙侣元宝.
    Yuanbao { amount: u64 },
    /// A catalogue item.
    Item { name: String, count: u32 },
    /// Random inlay gems rolled when claimed.
    RandomInlayGem { count: u32 },
    /// A permanent title.
    Title { title: String },
}

impl MailAttachment {
    fn validate(&self) -> Result<(), String> {
        let ok = match self {
            Self::Numen { amount } => *amount > 0,
            Self::Gold { amount } | Self::Yuanbao { amount } => *amount > 0,
            Self::Item { name, count } => !name.is_empty() && *count > 0,
            Self::RandomInlayGem { count } => *count > 0,
            Self::Title { title } => !title.is_empty(),
        };
        ok.then_some(())
            .ok_or_else(|| format!("invalid mail attachment {self:?}"))
    }
}

/// A stored mail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mail {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub sender: String,
    /// Unix milliseconds when it arrived.
    pub sent_ms: i64,
    /// Reward-ledger source of the attachments, e.g.
    /// `wind_terrace.clear:difficulty=普通 grade=S`; a claim is ledgered as
    /// `mail:<source>`.
    pub source: String,
    pub attachments: Vec<MailAttachment>,
    pub read: bool,
    /// The attachments were granted (always true for a mail without any).
    pub claimed: bool,
}

impl Mail {
    /// Attachments still waiting to be claimed.
    pub fn claimable(&self) -> bool {
        !self.claimed && !self.attachments.is_empty()
    }
}

/// A mail to deliver: what a rewards system hands to [`MailboxState::deliver`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMail {
    pub title: String,
    pub body: String,
    pub sender: String,
    pub source: String,
    pub attachments: Vec<MailAttachment>,
}

/// Per-character 邮箱, stored in the player save. Saves made before
/// 2026-11-30 lack it and decode as [`MailboxState::default`] (empty).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MailboxState {
    pub schema_version: u32,
    /// Id of the next mail (ids only grow, so a stale client id never
    /// names a newer mail).
    pub next_id: u64,
    /// Oldest first.
    pub mails: Vec<Mail>,
}

impl Default for MailboxState {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            next_id: 1,
            mails: Vec::new(),
        }
    }
}

impl MailboxState {
    /// Fail closed on an unknown version or a malformed record.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "unknown mailbox schema version {} (expected {SCHEMA_VERSION})",
                self.schema_version
            ));
        }
        if self.mails.len() > MAX_MAILS {
            return Err(format!(
                "{} mails exceed the limit {MAX_MAILS}",
                self.mails.len()
            ));
        }
        let mut last = 0;
        for mail in &self.mails {
            if mail.id == 0 || mail.id <= last || mail.id >= self.next_id {
                return Err(format!(
                    "mail id {} out of order (next {})",
                    mail.id, self.next_id
                ));
            }
            last = mail.id;
            if mail.title.is_empty() {
                return Err(format!("mail {} has no title", mail.id));
            }
            if mail.attachments.is_empty() && !mail.claimed {
                return Err(format!(
                    "mail {} has nothing to claim but is unclaimed",
                    mail.id
                ));
            }
            mail.attachments
                .iter()
                .try_for_each(MailAttachment::validate)?;
        }
        Ok(())
    }

    /// Add a mail (a mail without attachments arrives claimed), then prune.
    /// Returns its id.
    pub fn deliver(&mut self, mail: NewMail, now_ms: i64) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let claimed = mail.attachments.is_empty();
        self.mails.push(Mail {
            id,
            title: mail.title,
            body: mail.body,
            sender: mail.sender,
            sent_ms: now_ms,
            source: mail.source,
            attachments: mail.attachments,
            read: false,
            claimed,
        });
        self.prune(now_ms);
        id
    }

    /// Drop claimed mails older than [`CLAIMED_KEEP_MS`], then the oldest
    /// claimed mails while more than [`MAX_KEPT_MAILS`] are kept. Mails with
    /// unclaimed attachments always stay.
    pub fn prune(&mut self, now_ms: i64) {
        self.mails.retain(|mail| {
            mail.claimable() || now_ms.saturating_sub(mail.sent_ms) < CLAIMED_KEEP_MS
        });
        let mut excess = self.mails.len().saturating_sub(MAX_KEPT_MAILS);
        if excess > 0 {
            self.mails.retain(|mail| {
                if excess > 0 && !mail.claimable() {
                    excess -= 1;
                    false
                } else {
                    true
                }
            });
        }
    }

    pub fn mail(&self, id: u64) -> Option<&Mail> {
        self.mails.iter().find(|mail| mail.id == id)
    }

    pub fn mail_mut(&mut self, id: u64) -> Option<&mut Mail> {
        self.mails.iter_mut().find(|mail| mail.id == id)
    }

    /// Mails whose attachments wait to be claimed.
    pub fn unclaimed(&self) -> usize {
        self.mails.iter().filter(|mail| mail.claimable()).count()
    }

    pub fn unread(&self) -> usize {
        self.mails.iter().filter(|mail| !mail.read).count()
    }

    /// 删除已读: remove read mails with nothing left to claim. Returns how
    /// many were removed.
    pub fn delete_read(&mut self) -> usize {
        let before = self.mails.len();
        self.mails.retain(|mail| !mail.read || mail.claimable());
        before - self.mails.len()
    }
}
