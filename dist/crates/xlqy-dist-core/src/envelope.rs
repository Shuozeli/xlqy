//! Signed envelope (`Signed` root, file identifier `XDS1`).
//!
//! Signature message: `"XLQY-DIST-SIG-v1\0" || payload_type || "\0" || payload`
//! (domain separation, so a signature over one payload type can never be
//! replayed as another). The outer buffer must be byte-identical to its
//! canonical re-encoding, so flipping *any* byte of a file is rejected, even
//! padding that the FlatBuffers verifier would ignore.

use std::collections::BTreeSet;

use anyhow::{bail, ensure, Context, Result};
use ed25519_dalek::{Signature as EdSignature, Signer, SigningKey, VerifyingKey};

use crate::keys::key_id;
use crate::schema::xlqy::dist as fb;

pub const DOMAIN: &[u8] = b"XLQY-DIST-SIG-v1\0";
pub const MANIFEST_TYPE: &str = "xlqy.dist.manifest.v1";
pub const CHANNEL_TYPE: &str = "xlqy.dist.channel.v1";
pub const KEYSET_TYPE: &str = "xlqy.dist.keyset.v1";

/// Largest envelope accepted (manifests for ~35k entries are a few MiB).
pub const MAX_ENVELOPE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureBytes {
    pub key_id: [u8; 8],
    pub signature: [u8; 64],
}

/// The keys a verifier trusts for one payload type, and how many distinct
/// trusted keys must sign.
#[derive(Clone, Debug)]
pub struct TrustedKeys {
    pub keys: Vec<VerifyingKey>,
    pub threshold: usize,
}

/// Bytes covered by a signature.
pub fn signing_message(payload_type: &str, payload: &[u8]) -> Vec<u8> {
    let mut message = Vec::with_capacity(DOMAIN.len() + payload_type.len() + 1 + payload.len());
    message.extend_from_slice(DOMAIN);
    message.extend_from_slice(payload_type.as_bytes());
    message.push(0);
    message.extend_from_slice(payload);
    message
}

/// Sign `payload` with every key and return the canonical envelope bytes.
pub fn seal(payload_type: &str, payload: &[u8], signers: &[&SigningKey]) -> Result<Vec<u8>> {
    ensure!(!signers.is_empty(), "at least one signing key is required");
    let message = signing_message(payload_type, payload);
    let signatures: Vec<SignatureBytes> = signers
        .iter()
        .map(|key| SignatureBytes {
            key_id: key_id(&key.verifying_key()),
            signature: key.sign(&message).to_bytes(),
        })
        .collect();
    encode_signed(payload_type, payload, &signatures)
}

/// Canonical encoding: signatures sorted by key id, no duplicates.
pub fn encode_signed(
    payload_type: &str,
    payload: &[u8],
    signatures: &[SignatureBytes],
) -> Result<Vec<u8>> {
    let mut sorted = signatures.to_vec();
    sorted.sort_by_key(|a| a.key_id);
    for pair in sorted.windows(2) {
        ensure!(
            pair[0].key_id != pair[1].key_id,
            "duplicate signature key id"
        );
    }
    let mut fbb = flatbuffers::FlatBufferBuilder::with_capacity(payload.len() + 256);
    let sig_offsets: Vec<_> = sorted
        .iter()
        .map(|sig| {
            let key_id = fbb.create_vector(&sig.key_id);
            let ed25519 = fbb.create_vector(&sig.signature);
            fb::Signature::create(
                &mut fbb,
                &fb::SignatureArgs {
                    key_id: Some(key_id),
                    ed25519: Some(ed25519),
                },
            )
        })
        .collect();
    let signatures = fbb.create_vector(&sig_offsets);
    let payload = fbb.create_vector(payload);
    let payload_type = fbb.create_string(payload_type);
    let root = fb::Signed::create(
        &mut fbb,
        &fb::SignedArgs {
            payload_type: Some(payload_type),
            payload: Some(payload),
            signatures: Some(signatures),
        },
    );
    fb::finish_signed_buffer(&mut fbb, root);
    Ok(fbb.finished_data().to_vec())
}

/// Parsed but *unverified* envelope. Only for tooling that inspects its own
/// store; anything crossing a trust boundary must use [`open`].
pub struct Unverified {
    pub payload_type: String,
    pub payload: Vec<u8>,
    pub signatures: Vec<SignatureBytes>,
}

/// Parse and canonical-check an envelope without checking signatures.
pub fn parse_unverified(bytes: &[u8]) -> Result<Unverified> {
    ensure!(bytes.len() <= MAX_ENVELOPE_BYTES, "envelope too large");
    ensure!(
        fb::signed_buffer_has_identifier(bytes),
        "missing XDS1 file identifier"
    );
    let opts = flatbuffers::VerifierOptions {
        max_tables: 64,
        max_apparent_size: MAX_ENVELOPE_BYTES,
        ..Default::default()
    };
    let signed = flatbuffers::root_with_opts::<fb::Signed>(&opts, bytes)
        .context("envelope is not a valid Signed FlatBuffer")?;
    let payload = signed
        .payload()
        .context("missing payload")?
        .bytes()
        .to_vec();
    let mut signatures = Vec::new();
    for sig in signed.signatures().context("missing signatures")? {
        let key_id: [u8; 8] = sig
            .key_id()
            .context("missing key id")?
            .bytes()
            .try_into()
            .map_err(|_| anyhow::anyhow!("key id must be 8 bytes"))?;
        let signature: [u8; 64] = sig
            .ed25519()
            .context("missing signature bytes")?
            .bytes()
            .try_into()
            .map_err(|_| anyhow::anyhow!("signature must be 64 bytes"))?;
        signatures.push(SignatureBytes { key_id, signature });
    }
    let parsed = Unverified {
        payload_type: signed.payload_type().to_string(),
        payload,
        signatures,
    };
    let canonical = encode_signed(&parsed.payload_type, &parsed.payload, &parsed.signatures)?;
    ensure!(canonical == bytes, "envelope is not canonically encoded");
    Ok(parsed)
}

/// Verify an envelope and return its payload. Fails closed on: wrong payload
/// type, non-canonical bytes, too few valid signatures from distinct trusted
/// keys, or any signature from a trusted key that does not verify.
pub fn open(bytes: &[u8], expected_type: &str, trusted: &TrustedKeys) -> Result<Vec<u8>> {
    ensure!(trusted.threshold >= 1, "trust threshold must be at least 1");
    let parsed = parse_unverified(bytes)?;
    if parsed.payload_type != expected_type {
        bail!(
            "wrong payload_type {:?}, expected {expected_type:?}",
            parsed.payload_type
        );
    }
    let message = signing_message(&parsed.payload_type, &parsed.payload);
    let mut valid: BTreeSet<[u8; 8]> = BTreeSet::new();
    for sig in &parsed.signatures {
        let Some(key) = trusted.keys.iter().find(|k| key_id(k) == sig.key_id) else {
            continue; // unknown key: ignored, does not count
        };
        key.verify_strict(&message, &EdSignature::from_bytes(&sig.signature))
            .map_err(|_| {
                anyhow::anyhow!("signature by key {} is invalid", hex::encode(sig.key_id))
            })?;
        valid.insert(sig.key_id);
    }
    if valid.len() < trusted.threshold {
        bail!(
            "{} valid trusted signature(s), {} required",
            valid.len(),
            trusted.threshold
        );
    }
    Ok(parsed.payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::generate_signing_key;

    fn trusted(key: &SigningKey) -> TrustedKeys {
        TrustedKeys {
            keys: vec![key.verifying_key()],
            threshold: 1,
        }
    }

    #[test]
    fn sealed_envelope_opens_with_the_trusted_key() {
        // Arrange
        let key = generate_signing_key().unwrap();
        let sealed = seal(MANIFEST_TYPE, b"payload bytes", &[&key]).unwrap();

        // Act
        let payload = open(&sealed, MANIFEST_TYPE, &trusted(&key)).unwrap();

        // Assert
        assert_eq!(payload, b"payload bytes");
    }

    #[test]
    fn tampering_any_byte_is_rejected() {
        // Arrange
        let key = generate_signing_key().unwrap();
        let sealed = seal(CHANNEL_TYPE, b"channel pointer payload", &[&key]).unwrap();
        let keys = trusted(&key);

        // Act
        let accepted: Vec<usize> = (0..sealed.len())
            .filter(|&index| {
                let mut tampered = sealed.clone();
                tampered[index] ^= 0x01;
                open(&tampered, CHANNEL_TYPE, &keys).is_ok()
            })
            .collect();

        // Assert
        assert!(
            accepted.is_empty(),
            "tampered offsets accepted: {accepted:?}"
        );
    }

    #[test]
    fn wrong_payload_type_is_rejected() {
        // Arrange
        let key = generate_signing_key().unwrap();
        let sealed = seal(MANIFEST_TYPE, b"x", &[&key]).unwrap();

        // Act
        let result = open(&sealed, CHANNEL_TYPE, &trusted(&key));

        // Assert
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("wrong payload_type"));
    }

    #[test]
    fn signature_cannot_be_moved_to_another_payload_type() {
        // Arrange: re-wrap a manifest signature under the channel type.
        let key = generate_signing_key().unwrap();
        let sealed = seal(MANIFEST_TYPE, b"x", &[&key]).unwrap();
        let parsed = parse_unverified(&sealed).unwrap();
        let forged = encode_signed(CHANNEL_TYPE, b"x", &parsed.signatures).unwrap();

        // Act
        let result = open(&forged, CHANNEL_TYPE, &trusted(&key));

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn untrusted_signer_is_rejected() {
        // Arrange
        let signer = generate_signing_key().unwrap();
        let other = generate_signing_key().unwrap();
        let sealed = seal(KEYSET_TYPE, b"x", &[&signer]).unwrap();

        // Act
        let result = open(&sealed, KEYSET_TYPE, &trusted(&other));

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn sealing_is_deterministic() {
        // Arrange
        let key = generate_signing_key().unwrap();

        // Act
        let first = seal(MANIFEST_TYPE, b"same", &[&key]).unwrap();
        let second = seal(MANIFEST_TYPE, b"same", &[&key]).unwrap();

        // Assert
        assert_eq!(first, second);
    }
}
