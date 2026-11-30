//! Blob encoding: concatenated segment bytes compressed as one zstd frame,
//! named by the SHA-256 of the stored bytes. Decoding is bounded by the
//! manifest's `decoded_length` (compression-bomb safe) and checks all four
//! digests/lengths.

use anyhow::{ensure, Context, Result};

use crate::model::BlobRef;
use crate::{hex_hash, sha256};

/// Compress `decoded` deterministically at `level` (single-threaded, content
/// size recorded, no frame checksum: integrity comes from SHA-256).
pub fn encode_blob(decoded: &[u8], level: i32) -> Result<(Vec<u8>, BlobRef)> {
    let mut compressor = zstd::bulk::Compressor::new(level)?;
    compressor.include_checksum(false)?;
    compressor.include_contentsize(true)?;
    let stored = compressor.compress(decoded)?;
    let blob = BlobRef {
        sha256: sha256(&stored),
        stored_length: stored.len() as u64,
        decoded_length: decoded.len() as u64,
        decoded_sha256: sha256(decoded),
    };
    Ok((stored, blob))
}

/// Verify stored bytes against the manifest and return the decoded bytes.
pub fn decode_blob(stored: &[u8], blob: &BlobRef) -> Result<Vec<u8>> {
    let name = hex_hash(&blob.sha256);
    ensure!(
        stored.len() as u64 == blob.stored_length,
        "blob {name}: stored length {} != {}",
        stored.len(),
        blob.stored_length
    );
    ensure!(
        sha256(stored) == blob.sha256,
        "blob {name}: stored sha256 mismatch"
    );
    let capacity = usize::try_from(blob.decoded_length).context("decoded length overflow")?;
    let decoded = zstd::bulk::decompress(stored, capacity)
        .with_context(|| format!("blob {name}: zstd decode failed or exceeded {capacity} bytes"))?;
    ensure!(
        decoded.len() as u64 == blob.decoded_length,
        "blob {name}: decoded length {} != {}",
        decoded.len(),
        blob.decoded_length
    );
    ensure!(
        sha256(&decoded) == blob.decoded_sha256,
        "blob {name}: decoded sha256 mismatch"
    );
    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_round_trips() {
        // Arrange
        let decoded = b"hello hello hello hello".repeat(100);

        // Act
        let (stored, blob) = encode_blob(&decoded, 19).unwrap();
        let back = decode_blob(&stored, &blob).unwrap();

        // Assert
        assert_eq!(back, decoded);
        assert!(stored.len() < decoded.len());
    }

    #[test]
    fn encoding_is_deterministic() {
        // Arrange
        let decoded: Vec<u8> = (0..200_000u32).map(|i| (i * 31 % 251) as u8).collect();

        // Act
        let (a, _) = encode_blob(&decoded, 19).unwrap();
        let (b, _) = encode_blob(&decoded, 19).unwrap();

        // Assert
        assert_eq!(a, b);
    }

    #[test]
    fn decoded_length_lie_is_rejected() {
        // Arrange: manifest claims a smaller decoded size (bomb guard).
        let decoded = vec![0u8; 1 << 20];
        let (stored, mut blob) = encode_blob(&decoded, 3).unwrap();
        blob.decoded_length = 1024;

        // Act
        let result = decode_blob(&stored, &blob);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn tampered_blob_is_rejected() {
        // Arrange
        let (mut stored, blob) = encode_blob(b"payload payload payload", 19).unwrap();
        let last = stored.len() - 1;
        stored[last] ^= 0xff;

        // Act
        let result = decode_blob(&stored, &blob);

        // Assert
        assert!(result.is_err());
    }
}
