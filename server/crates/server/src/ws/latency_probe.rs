//! `C2sPing` → `S2cPong` echo on the transport loop.
//!
//! Source GameMain.cpp answers NM_PING without touching gameplay; the client
//! sends one every 60 s (1500 ticks at 25 fps). The reply is built here and
//! written straight back, before any session or world lock, and a small
//! per-connection budget drops floods instead of replying to them.

use crate::session::{Out, Outgoing};
use std::time::{Duration, Instant};

use xlqy3_shared::models::C2sMsg;

const WINDOW: Duration = Duration::from_secs(10);
const PINGS_PER_WINDOW: u8 = 5;

/// What the transport loop does with one inbound message.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum PingAnswer {
    /// Not a ping: continue with normal handling.
    NotPing,
    /// Write this `S2cPong` frame and skip game handling.
    Reply(Vec<u8>),
    /// Over budget: drop silently; the client keeps its last value.
    Dropped,
}

pub(super) struct PingLimiter {
    window_start: Instant,
    used: u8,
}

impl PingLimiter {
    pub(super) fn new() -> Self {
        Self::starting_at(Instant::now())
    }

    fn starting_at(now: Instant) -> Self {
        Self {
            window_start: now,
            used: 0,
        }
    }

    fn allow_at(&mut self, now: Instant) -> bool {
        if now.duration_since(self.window_start) >= WINDOW {
            self.window_start = now;
            self.used = 0;
        }
        if self.used >= PINGS_PER_WINDOW {
            return false;
        }
        self.used += 1;
        true
    }
}

pub(super) fn answer(msg: &C2sMsg, limiter: &mut PingLimiter) -> PingAnswer {
    answer_at(msg, limiter, Instant::now())
}

/// Answer a ping on `send`; true when the message was a ping (replied to or
/// dropped) and must not reach session handling.
pub(super) async fn consume(
    send: &mut Out,
    msg: &C2sMsg,
    limiter: &mut PingLimiter,
) -> anyhow::Result<bool> {
    match answer(msg, limiter) {
        PingAnswer::NotPing => Ok(false),
        PingAnswer::Dropped => Ok(true),
        PingAnswer::Reply(frame) => {
            send.push(Outgoing::Encoded(frame));
            Ok(true)
        }
    }
}

fn answer_at(msg: &C2sMsg, limiter: &mut PingLimiter, now: Instant) -> PingAnswer {
    let C2sMsg::Ping { nonce } = msg else {
        return PingAnswer::NotPing;
    };
    if !limiter.allow_at(now) {
        return PingAnswer::Dropped;
    }
    PingAnswer::Reply(xlqy3_shared::latency::pong_frame(*nonce))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_is_echoed_with_the_same_nonce() {
        // Arrange
        let mut limiter = PingLimiter::new();
        let ping = C2sMsg::Ping { nonce: 42 };

        // Act
        let answer = answer(&ping, &mut limiter);

        // Assert
        let PingAnswer::Reply(frame) = answer else {
            panic!("expected a pong frame, got {answer:?}");
        };
        assert_eq!(xlqy3_shared::latency::pong_nonce(&frame), Some(42));
    }

    #[test]
    fn non_ping_messages_pass_through_without_spending_budget() {
        // Arrange
        let start = Instant::now();
        let mut limiter = PingLimiter::starting_at(start);
        let stand = C2sMsg::Sit;

        // Act
        let answers: Vec<_> = (0..20)
            .map(|_| answer_at(&stand, &mut limiter, start))
            .collect();

        // Assert
        assert!(answers.iter().all(|answer| *answer == PingAnswer::NotPing));
        assert_eq!(limiter.used, 0);
    }

    #[test]
    fn flood_beyond_the_window_budget_is_dropped() {
        // Arrange
        let start = Instant::now();
        let mut limiter = PingLimiter::starting_at(start);
        let ping = C2sMsg::Ping { nonce: 1 };

        // Act
        let answers: Vec<_> = (0..=PINGS_PER_WINDOW)
            .map(|_| answer_at(&ping, &mut limiter, start))
            .collect();

        // Assert
        let replies = answers
            .iter()
            .filter(|answer| matches!(answer, PingAnswer::Reply(_)))
            .count();
        assert_eq!(replies, usize::from(PINGS_PER_WINDOW));
        assert_eq!(answers.last(), Some(&PingAnswer::Dropped));
    }

    #[test]
    fn budget_refills_after_the_window() {
        // Arrange
        let start = Instant::now();
        let mut limiter = PingLimiter::starting_at(start);
        let ping = C2sMsg::Ping { nonce: 9 };
        for _ in 0..PINGS_PER_WINDOW {
            answer_at(&ping, &mut limiter, start);
        }

        // Act
        let later = answer_at(&ping, &mut limiter, start + WINDOW);

        // Assert
        assert!(matches!(later, PingAnswer::Reply(_)));
    }

    #[tokio::test]
    async fn consume_writes_the_pong_and_keeps_the_ping_out_of_session_handling() {
        // Arrange
        let mut sent = crate::session::Out::new();
        let mut limiter = PingLimiter::new();
        let ping = C2sMsg::Ping { nonce: 77 };

        // Act
        let handled = consume(&mut sent, &ping, &mut limiter)
            .await
            .expect("write pong");

        // Assert
        assert!(handled);
        assert_eq!(
            xlqy3_shared::latency::pong_nonce(&crate::session::outgoing::wire_bytes(&sent)),
            Some(77)
        );
    }
}
