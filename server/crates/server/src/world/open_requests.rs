//! Requests of other players that wait for an answer: team invitations and
//! applications, friend requests and trade requests.
//!
//! Every receiver has a short list for each kind. A second request no longer
//! pushes the first one away, each one ends by itself, and one sender counts
//! once, so nobody can fill another player's screen.
//!
//! Clients up to 3.0.5 keep one place for each kind, and every "it is over"
//! message empties it. So whenever a request ends, the first of the remaining
//! ones is sent again; newer clients take it for the one they already show.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use xlqy3_shared::models::S2cMsg;

use super::World;

/// Open requests of one kind that one player can have at a time.
pub(crate) const MAX_OPEN_REQUESTS: usize = 5;
/// The same time as a guild invitation (`GUILD_CAPABILITY_TTL_MS`).
pub(crate) const OPEN_REQUEST_TTL: Duration = Duration::from_secs(60);
/// A friend request is not urgent: its receiver may be away for a moment.
pub(crate) const FRIEND_REQUEST_TTL: Duration = Duration::from_secs(300);

/// What a sender reads whose request found no room.
pub(crate) fn too_many() -> String {
    xlqy3_shared::tr!("对方还有很多请求没有处理，请稍后再试").to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RequestKind {
    TeamInvitation,
    TeamApplication,
    Friend,
    Trade,
}

impl RequestKind {
    const ALL: [Self; 4] = [
        Self::TeamInvitation,
        Self::TeamApplication,
        Self::Friend,
        Self::Trade,
    ];

    fn ttl(self) -> Duration {
        match self {
            Self::Friend => FRIEND_REQUEST_TTL,
            _ => OPEN_REQUEST_TTL,
        }
    }

    fn message(self, sender: &str, active: bool) -> S2cMsg {
        let sender = sender.to_string();
        match self {
            Self::TeamInvitation => S2cMsg::TeamInvitation {
                leader: sender,
                active,
            },
            Self::TeamApplication => S2cMsg::TeamApplication {
                applicant: sender,
                active,
            },
            Self::Friend => S2cMsg::FriendInvitation {
                requester: sender,
                active,
            },
            Self::Trade if active => S2cMsg::TradeInvitation {
                requester_id: super::player_entity_id(&sender),
                requester_name: sender,
            },
            Self::Trade => {
                crate::direct_trade::terminal_message(&sender, false, "trade-invitation-missing")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenRequest {
    sender: String,
    until: Instant,
}

/// The open requests of one kind, by receiver, oldest first.
#[derive(Debug, Default)]
pub struct OpenRequests(HashMap<String, Vec<OpenRequest>>);

impl OpenRequests {
    fn of(&self, receiver: &str) -> &[OpenRequest] {
        self.0.get(receiver).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn has(&self, receiver: &str, sender: &str) -> bool {
        self.of(receiver)
            .iter()
            .any(|request| request.sender == sender)
    }

    /// Whether `receiver` has no room for a request of `sender`.
    pub(crate) fn is_full(&self, receiver: &str, sender: &str) -> bool {
        self.of(receiver).len() >= MAX_OPEN_REQUESTS && !self.has(receiver, sender)
    }

    /// Whether `sender` waits for the answer of somebody other than `receiver`.
    pub(crate) fn waits_for_another(&self, sender: &str, receiver: &str) -> bool {
        self.0.iter().any(|(other, requests)| {
            other != receiver && requests.iter().any(|request| request.sender == sender)
        })
    }

    /// Adds a request. A repeated one keeps its place and its time. Returns
    /// whether the request is open now (`false`: no room).
    pub(crate) fn open(&mut self, receiver: &str, sender: &str, until: Instant) -> bool {
        if self.has(receiver, sender) {
            return true;
        }
        if self.is_full(receiver, sender) {
            return false;
        }
        self.0
            .entry(receiver.to_string())
            .or_default()
            .push(OpenRequest {
                sender: sender.to_string(),
                until,
            });
        true
    }

    /// Takes a request away; returns whether it was open.
    pub(crate) fn close(&mut self, receiver: &str, sender: &str) -> bool {
        !self
            .take(|to, request| to == receiver && request.sender == sender)
            .is_empty()
    }

    /// Takes away everything sent to or by `name`, as (receiver, sender).
    pub(crate) fn forget(&mut self, name: &str) -> Vec<(String, String)> {
        self.take(|receiver, request| receiver == name || request.sender == name)
    }

    fn expire(&mut self, now: Instant) -> Vec<(String, String)> {
        self.take(|_, request| request.until <= now)
    }

    fn take(&mut self, ended: impl Fn(&str, &OpenRequest) -> bool) -> Vec<(String, String)> {
        let mut taken = Vec::new();
        self.0.retain(|receiver, requests| {
            requests.retain(|request| {
                let ended = ended(receiver, request);
                if ended {
                    taken.push((receiver.clone(), request.sender.clone()));
                }
                !ended
            });
            !requests.is_empty()
        });
        taken
    }

    fn rename(&mut self, old: &str, new: &str) {
        if let Some(requests) = self.0.remove(old) {
            self.0.insert(new.to_string(), requests);
        }
        for request in self.0.values_mut().flatten() {
            if request.sender == old {
                request.sender = new.to_string();
            }
        }
    }

    /// A request that does not end during a test.
    #[cfg(test)]
    pub(crate) fn insert(&mut self, receiver: String, sender: String) {
        let until = Instant::now() + Duration::from_secs(86_400);
        assert!(self.open(&receiver, &sender, until));
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn senders(&self, receiver: &str) -> Vec<&str> {
        self.of(receiver)
            .iter()
            .map(|request| request.sender.as_str())
            .collect()
    }
}

impl World {
    pub(crate) fn open_requests(&self, kind: RequestKind) -> &OpenRequests {
        match kind {
            RequestKind::TeamInvitation => &self.pending_party_invites,
            RequestKind::TeamApplication => &self.pending_party_applications,
            RequestKind::Friend => &self.pending_friend_invites,
            RequestKind::Trade => &self.pending_trade_requests,
        }
    }

    pub(crate) fn open_requests_mut(&mut self, kind: RequestKind) -> &mut OpenRequests {
        match kind {
            RequestKind::TeamInvitation => &mut self.pending_party_invites,
            RequestKind::TeamApplication => &mut self.pending_party_applications,
            RequestKind::Friend => &mut self.pending_friend_invites,
            RequestKind::Trade => &mut self.pending_trade_requests,
        }
    }

    /// Adds a request which ends by itself; `false` when `receiver` has too
    /// many open ones already.
    pub(crate) fn open_request(&mut self, kind: RequestKind, receiver: &str, sender: &str) -> bool {
        let until = self.simulation_clock.now() + kind.ttl();
        self.open_requests_mut(kind).open(receiver, sender, until)
    }

    /// Sends the first request that still waits once more, after another one
    /// of its kind ended (see the head of this file).
    pub(crate) fn show_next_request(&self, kind: RequestKind, receiver: &str) {
        let can_answer = match kind {
            RequestKind::TeamInvitation => self.parties.find_by_member(receiver).is_none(),
            RequestKind::TeamApplication => self.parties.find_by_leader(receiver).is_some(),
            RequestKind::Friend => true,
            RequestKind::Trade => !self.direct_trades.is_in_trade(&receiver.to_string()),
        };
        let next = self.open_requests(kind).of(receiver).first();
        if let Some(next) = next.filter(|_| can_answer) {
            self.mailboxes
                .messages
                .post(receiver, kind.message(&next.sender, true));
        }
    }

    /// Ends the requests whose time ran out. Only the receiver hears of it:
    /// a sender on the receiver's black list must not find out by the silence.
    pub(crate) fn expire_open_requests(&mut self) {
        let now = self.simulation_clock.now();
        for kind in RequestKind::ALL {
            for (receiver, sender) in self.open_requests_mut(kind).expire(now) {
                self.mailboxes
                    .messages
                    .post(&receiver, kind.message(&sender, false));
                self.show_next_request(kind, &receiver);
            }
        }
    }

    /// Ends what `sender` asks `receiver`, who just put them on the black list.
    pub(crate) fn end_requests_from(&mut self, receiver: &str, sender: &str) {
        for kind in RequestKind::ALL {
            if self.open_requests_mut(kind).close(receiver, sender) {
                self.mailboxes
                    .messages
                    .post(receiver, kind.message(sender, false));
                self.show_next_request(kind, receiver);
            }
        }
    }

    pub(super) fn rename_in_open_requests(&mut self, old: &str, new: &str) {
        for kind in RequestKind::ALL {
            self.open_requests_mut(kind).rename(old, new);
        }
    }

    /// Ends the team requests of a character that has fully disconnected.
    /// Parked characters keep theirs.
    pub(crate) fn clear_party_invites_for(&mut self, name: &str) {
        self.end_requests_of(RequestKind::TeamInvitation, name);
        self.end_requests_of(RequestKind::TeamApplication, name);
    }

    pub(crate) fn clear_friend_invites_for(&mut self, name: &str) {
        self.end_requests_of(RequestKind::Friend, name);
    }

    /// Ends what `name` sent and received; trade requests end in
    /// `direct_trade::cancel_for`, which tells both sides why.
    fn end_requests_of(&mut self, kind: RequestKind, name: &str) {
        for (receiver, sender) in self.open_requests_mut(kind).forget(name) {
            if receiver != name {
                self.mailboxes
                    .messages
                    .post(&receiver, kind.message(&sender, false));
                self.show_next_request(kind, &receiver);
            }
        }
    }
}

#[cfg(test)]
#[path = "open_requests_tests.rs"]
mod tests;
