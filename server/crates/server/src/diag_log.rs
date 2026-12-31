//! 3.0.8 dynamic on-demand client diagnostic log request ledger.
//!
//! Pure in-memory state owned by `World` (zero blocking I/O, zero locks) so the
//! game thread stays 100% `game_thread_ratchet` clean. Issues single-use
//! 256-bit random tokens with strict TTL, per-character cooldown, size bounds,
//! and anti-replay consumption. Upload URLs and storage paths come solely from
//! environment/runtime configuration and are never hardcoded in the repository.

use std::collections::{HashMap, VecDeque};

use anyhow::{bail, ensure, Result};
use rand::RngCore;
use xlqy3_shared::models::S2cMsg;

pub const DEFAULT_TTL_SECS: u32 = 600;
pub const MIN_TTL_SECS: u32 = 60;
pub const MAX_TTL_SECS: u32 = 3_600;
pub const DEFAULT_MAX_BYTES: u32 = 512 * 1024;
pub const HARD_MAX_BYTES: u32 = 1024 * 1024;
pub const MAX_UNCOMPRESSED_BYTES: usize = 2 * 1024 * 1024;
pub const CHARACTER_COOLDOWN_MS: u64 = 10 * 60 * 1_000;
pub const MAX_BATCH_CLIENTS: usize = 20;
const MAX_KEPT_ENTRIES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagLogStatus {
    Pending,
    Uploaded,
    Expired,
}

impl DiagLogStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Uploaded => "uploaded",
            Self::Expired => "expired",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DiagLogEntry {
    pub request_id: String,
    pub character: String,
    pub token: String,
    pub upload_url: String,
    pub include: String,
    pub issued_at_ms: u64,
    pub expires_unix_ms: u64,
    pub max_bytes: u32,
    pub status: DiagLogStatus,
    pub uploaded_bytes: usize,
}

#[derive(Debug, Default)]
pub struct DiagLogLedger {
    entries: HashMap<String, DiagLogEntry>,
    order: VecDeque<String>,
    last_issued_by_char: HashMap<String, u64>,
}

fn random_hex(bytes_len: usize) -> String {
    let mut raw = vec![0u8; bytes_len];
    rand::rngs::OsRng.fill_bytes(&mut raw);
    let mut hex = String::with_capacity(bytes_len * 2);
    for b in raw {
        use std::fmt::Write as _;
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

impl DiagLogLedger {
    /// Issue one single-use diagnostic log request for `character`.
    pub fn issue_request(
        &mut self,
        character: &str,
        upload_url: &str,
        ttl_secs: u32,
        max_bytes: u32,
        include: &str,
        now_ms: u64,
    ) -> Result<(DiagLogEntry, S2cMsg)> {
        let character = character.trim();
        ensure!(!character.is_empty(), "character name is required");
        let upload_url = upload_url.trim();
        ensure!(
            upload_url.starts_with("https://")
                || upload_url.starts_with("http://127.0.0.1")
                || upload_url.starts_with("http://localhost"),
            "upload_url must be https:// (or localhost for testing)"
        );
        ensure!(
            (MIN_TTL_SECS..=MAX_TTL_SECS).contains(&ttl_secs),
            "ttl must be between {MIN_TTL_SECS} and {MAX_TTL_SECS} seconds"
        );
        ensure!(
            (1..=HARD_MAX_BYTES).contains(&max_bytes),
            "max_bytes must be between 1 and {HARD_MAX_BYTES}"
        );
        if let Some(&last_ms) = self.last_issued_by_char.get(character) {
            if now_ms.saturating_sub(last_ms) < CHARACTER_COOLDOWN_MS {
                bail!("character cooldown active (max 1 request per 10 minutes)");
            }
        }

        let request_id = format!("diag-{}-{}", now_ms, random_hex(6));
        let token = random_hex(32); // 256-bit single-use random secret
        let expires_unix_ms = now_ms.saturating_add(u64::from(ttl_secs) * 1_000);
        let include = if include.trim().is_empty() {
            "game,launcher".to_owned()
        } else {
            include.trim().to_owned()
        };
        let entry = DiagLogEntry {
            request_id: request_id.clone(),
            character: character.to_owned(),
            token: token.clone(),
            upload_url: upload_url.to_owned(),
            include: include.clone(),
            issued_at_ms: now_ms,
            expires_unix_ms,
            max_bytes,
            status: DiagLogStatus::Pending,
            uploaded_bytes: 0,
        };
        let msg = S2cMsg::DiagnosticLogRequest {
            request_id: request_id.clone(),
            upload_url: upload_url.to_owned(),
            token,
            expires_unix_ms,
            max_bytes,
            include,
        };

        self.last_issued_by_char.insert(character.to_owned(), now_ms);
        self.entries.insert(request_id.clone(), entry.clone());
        self.order.push_back(request_id);
        while self.order.len() > MAX_KEPT_ENTRIES {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            }
        }
        Ok((entry, msg))
    }

    /// Validate and consume a single-use upload token. Rejects unknown, wrong,
    /// expired, replayed, or oversized uploads.
    pub fn consume_upload(
        &mut self,
        request_id: &str,
        token: &str,
        payload_len: usize,
        now_ms: u64,
    ) -> Result<DiagLogEntry> {
        let Some(entry) = self.entries.get_mut(request_id) else {
            bail!("unknown request_id");
        };
        if entry.status == DiagLogStatus::Uploaded {
            bail!("token already used");
        }
        if now_ms > entry.expires_unix_ms {
            entry.status = DiagLogStatus::Expired;
            bail!("request expired");
        }
        if !constant_time_eq(entry.token.as_bytes(), token.as_bytes()) {
            bail!("invalid token");
        }
        if payload_len == 0 || payload_len > usize::try_from(entry.max_bytes).unwrap_or(0) {
            bail!("payload size out of bounds");
        }
        entry.status = DiagLogStatus::Uploaded;
        entry.uploaded_bytes = payload_len;
        Ok(entry.clone())
    }

    /// List the most recent diagnostic log requests (newest first), refreshing
    /// expiry status against `now_ms`.
    pub fn list_recent(&mut self, limit: usize, now_ms: u64) -> Vec<DiagLogEntry> {
        for entry in self.entries.values_mut() {
            if entry.status == DiagLogStatus::Pending && now_ms > entry.expires_unix_ms {
                entry.status = DiagLogStatus::Expired;
            }
        }
        self.order
            .iter()
            .rev()
            .take(limit)
            .filter_map(|id| self.entries.get(id).cloned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_use_token_enforces_expiry_replay_cooldown_and_size_caps() {
        let mut ledger = DiagLogLedger::default();
        let now = 1_700_000_000_000u64;
        let (entry, msg) = ledger
            .issue_request(
                "测试侠客",
                "https://diag.example.com/v1/diag-log",
                DEFAULT_TTL_SECS,
                DEFAULT_MAX_BYTES,
                "game,launcher",
                now,
            )
            .expect("issue request");
        assert_eq!(entry.token.len(), 64);
        assert!(matches!(msg, S2cMsg::DiagnosticLogRequest { max_bytes: 524_288, .. }));

        // Per-character 10-minute cooldown blocks immediate second request.
        assert!(ledger
            .issue_request(
                "测试侠客",
                "https://diag.example.com/v1/diag-log",
                600,
                512 * 1024,
                "game",
                now + 60_000,
            )
            .is_err());

        // Wrong token and oversized payload are rejected without consuming the token.
        assert!(ledger
            .consume_upload(&entry.request_id, "wrong", 1024, now + 1_000)
            .is_err());
        assert!(ledger
            .consume_upload(
                &entry.request_id,
                &entry.token,
                (DEFAULT_MAX_BYTES + 1) as usize,
                now + 1_000
            )
            .is_err());

        // Valid upload succeeds once; replay immediately fails.
        let consumed = ledger
            .consume_upload(&entry.request_id, &entry.token, 4096, now + 2_000)
            .expect("first upload succeeds");
        assert_eq!(consumed.status, DiagLogStatus::Uploaded);
        assert_eq!(consumed.uploaded_bytes, 4096);
        assert!(ledger
            .consume_upload(&entry.request_id, &entry.token, 4096, now + 3_000)
            .is_err());

        // After 10-minute cooldown, a new request is allowed and expires after TTL.
        let (entry2, _) = ledger
            .issue_request(
                "测试侠客",
                "https://diag.example.com/v1/diag-log",
                60,
                64 * 1024,
                "game",
                now + CHARACTER_COOLDOWN_MS,
            )
            .expect("allowed after cooldown");
        assert!(ledger
            .consume_upload(
                &entry2.request_id,
                &entry2.token,
                100,
                entry2.expires_unix_ms + 1
            )
            .is_err());
        let recent = ledger.list_recent(10, entry2.expires_unix_ms + 1);
        assert_eq!(recent[0].status, DiagLogStatus::Expired);
    }
}
