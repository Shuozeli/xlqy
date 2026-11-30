//! Rollback / replay protection (design §3.5, §7). The launcher persists the
//! last accepted key-set version and, per channel, the last accepted `seq`
//! and pointer digest.

use std::collections::BTreeMap;

use anyhow::{bail, Result};

use crate::model::{ChannelPointer, KeySet};
use crate::Hash;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustState {
    pub keyset_version: u64,
    pub keyset_digest: Option<Hash>,
    /// channel -> (seq, sha256 of the signed pointer file)
    pub channels: BTreeMap<String, (u64, Hash)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Freshness {
    New,
    Unchanged,
}

impl TrustState {
    /// Accept a verified key set. Lower versions are rollbacks; the same
    /// version with different bytes is equivocation. Both are rejected.
    pub fn accept_keyset(&mut self, keyset: &KeySet, digest: Hash) -> Result<Freshness> {
        let freshness = check(
            self.keyset_version,
            self.keyset_digest,
            keyset.version,
            digest,
        )
        .map_err(|e| anyhow::anyhow!("keyset: {e}"))?;
        self.keyset_version = keyset.version;
        self.keyset_digest = Some(digest);
        Ok(freshness)
    }

    /// Accept a verified channel pointer: `seq` must be strictly greater than
    /// the last seen value, or equal with identical bytes (a re-fetch).
    pub fn accept_channel(&mut self, pointer: &ChannelPointer, digest: Hash) -> Result<Freshness> {
        let (last_seq, last_digest) = match self.channels.get(&pointer.channel) {
            Some((seq, digest)) => (*seq, Some(*digest)),
            None => (0, None),
        };
        let freshness = check(last_seq, last_digest, pointer.seq, digest)
            .map_err(|e| anyhow::anyhow!("channel {:?}: {e}", pointer.channel))?;
        self.channels
            .insert(pointer.channel.clone(), (pointer.seq, digest));
        Ok(freshness)
    }
}

fn check(last: u64, last_digest: Option<Hash>, seen: u64, digest: Hash) -> Result<Freshness> {
    if seen < last {
        bail!("rollback: seq {seen} < last accepted {last}");
    }
    if seen == last {
        return match last_digest {
            Some(previous) if previous == digest => Ok(Freshness::Unchanged),
            Some(_) => bail!("equivocation: different content for seq {seen}"),
            None if seen == 0 => bail!("seq must start at 1"),
            None => Ok(Freshness::New),
        };
    }
    Ok(Freshness::New)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pointer(seq: u64) -> ChannelPointer {
        ChannelPointer {
            channel: "beta".into(),
            seq,
            issued_unix: 0,
            expires_unix: 0,
            base_urls: vec![],
            entries: vec![],
            backup_base_urls: vec![],
        }
    }

    #[test]
    fn seq_rollback_is_rejected() {
        // Arrange
        let mut state = TrustState::default();
        state.accept_channel(&pointer(5), [5; 32]).unwrap();

        // Act
        let result = state.accept_channel(&pointer(4), [4; 32]);

        // Assert
        assert!(result.unwrap_err().to_string().contains("rollback"));
        assert_eq!(state.channels["beta"].0, 5);
    }

    #[test]
    fn same_seq_with_different_bytes_is_rejected() {
        // Arrange
        let mut state = TrustState::default();
        state.accept_channel(&pointer(5), [5; 32]).unwrap();

        // Act
        let result = state.accept_channel(&pointer(5), [6; 32]);

        // Assert
        assert!(result.unwrap_err().to_string().contains("equivocation"));
    }

    #[test]
    fn refetch_of_same_pointer_is_unchanged() {
        // Arrange
        let mut state = TrustState::default();
        state.accept_channel(&pointer(5), [5; 32]).unwrap();

        // Act
        let result = state.accept_channel(&pointer(5), [5; 32]).unwrap();

        // Assert
        assert_eq!(result, Freshness::Unchanged);
    }

    #[test]
    fn keyset_version_rollback_is_rejected() {
        // Arrange
        let mut state = TrustState::default();
        let keyset = |version| KeySet {
            version,
            release_keys: vec![],
            threshold: 1,
        };
        state.accept_keyset(&keyset(3), [3; 32]).unwrap();

        // Act
        let result = state.accept_keyset(&keyset(2), [2; 32]);

        // Assert
        assert!(result.is_err());
    }
}
