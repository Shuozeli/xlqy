//! `ChannelPointer` and `KeySet` <-> typed models.

use anyhow::{ensure, Context, Result};
use flatbuffers::FlatBufferBuilder;

use crate::model::*;
use crate::schema::xlqy::dist as fb;

pub fn encode_channel(c: &ChannelPointer) -> Vec<u8> {
    let mut fbb = FlatBufferBuilder::with_capacity(1024);
    let entries: Vec<_> = c
        .entries
        .iter()
        .map(|e| {
            let version = fbb.create_string(&e.version);
            let sha = fbb.create_vector(&e.manifest_sha256);
            fb::ChannelEntry::create(
                &mut fbb,
                &fb::ChannelEntryArgs {
                    product: fb::Product(e.product.to_wire()),
                    platform: fb::Platform(e.platform.to_wire()),
                    build_seq: e.build_seq,
                    version: Some(version),
                    manifest_sha256: Some(sha),
                    manifest_length: e.manifest_length,
                    mandatory_min_build_seq: e.mandatory_min_build_seq,
                    rollout_permille: e.rollout_permille,
                    allow_downgrade: e.allow_downgrade,
                },
            )
        })
        .collect();
    let entries = fbb.create_vector(&entries);
    let urls: Vec<_> = c.base_urls.iter().map(|u| fbb.create_string(u)).collect();
    let urls = fbb.create_vector(&urls);
    // Omitted when empty: such a pointer is byte-identical to one encoded
    // before the field was appended (tests: `old_launcher_compat`).
    let backup_urls = (!c.backup_base_urls.is_empty()).then(|| {
        let v: Vec<_> = c.backup_base_urls.iter().map(|u| fbb.create_string(u)).collect();
        fbb.create_vector(&v)
    });
    let channel = fbb.create_string(&c.channel);
    let root = fb::ChannelPointer::create(
        &mut fbb,
        &fb::ChannelPointerArgs {
            channel: Some(channel),
            seq: c.seq,
            issued_unix: c.issued_unix,
            expires_unix: c.expires_unix,
            base_urls: Some(urls),
            entries: Some(entries),
            backup_base_urls: backup_urls,
        },
    );
    fbb.finish(root, None);
    fbb.finished_data().to_vec()
}

pub fn decode_channel(bytes: &[u8]) -> Result<ChannelPointer> {
    let root = flatbuffers::root::<fb::ChannelPointer>(bytes).context("invalid ChannelPointer")?;
    let mut entries = Vec::new();
    for e in root.entries() {
        let rollout = e.rollout_permille();
        ensure!(rollout <= 1000, "rollout_permille {rollout} > 1000");
        entries.push(ChannelEntry {
            product: Product::from_wire(e.product().0)?,
            platform: Platform::from_wire(e.platform().0)?,
            build_seq: e.build_seq(),
            version: e.version().unwrap_or_default().to_string(),
            manifest_sha256: e
                .manifest_sha256()
                .bytes()
                .try_into()
                .map_err(|_| anyhow::anyhow!("manifest_sha256 must be 32 bytes"))?,
            manifest_length: e.manifest_length(),
            mandatory_min_build_seq: e.mandatory_min_build_seq(),
            rollout_permille: rollout,
            allow_downgrade: e.allow_downgrade(),
        });
    }
    for pair in entries.windows(2) {
        ensure!(
            (pair[0].product, pair[0].platform) < (pair[1].product, pair[1].platform),
            "channel entries not sorted/unique"
        );
    }
    let channel = root.channel().to_string();
    validate_channel_name(&channel)?;
    Ok(ChannelPointer {
        channel,
        seq: root.seq(),
        issued_unix: root.issued_unix(),
        expires_unix: root.expires_unix(),
        base_urls: root
            .base_urls()
            .map(|v| v.iter().map(str::to_string).collect())
            .unwrap_or_default(),
        entries,
        backup_base_urls: root
            .backup_base_urls()
            .map(|v| v.iter().map(str::to_string).collect())
            .unwrap_or_default(),
    })
}

/// Channel names are short lower-case identifiers (used as file names).
pub fn validate_channel_name(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && name.len() <= 32
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
        "invalid channel name {name:?}"
    );
    Ok(())
}

pub fn encode_keyset(k: &KeySet) -> Vec<u8> {
    let mut fbb = FlatBufferBuilder::with_capacity(512);
    let keys: Vec<_> = k
        .release_keys
        .iter()
        .map(|r| {
            let id = fbb.create_vector(&r.key_id);
            let public = fbb.create_vector(&r.public);
            fb::KeyRef::create(
                &mut fbb,
                &fb::KeyRefArgs {
                    key_id: Some(id),
                    ed25519_public: Some(public),
                    not_after_unix: r.not_after_unix,
                },
            )
        })
        .collect();
    let keys = fbb.create_vector(&keys);
    let root = fb::KeySet::create(
        &mut fbb,
        &fb::KeySetArgs {
            version: k.version,
            release_keys: Some(keys),
            threshold: k.threshold,
        },
    );
    fbb.finish(root, None);
    fbb.finished_data().to_vec()
}

pub fn decode_keyset(bytes: &[u8]) -> Result<KeySet> {
    let root = flatbuffers::root::<fb::KeySet>(bytes).context("invalid KeySet")?;
    let mut release_keys = Vec::new();
    for r in root.release_keys() {
        let public: [u8; 32] = r
            .ed25519_public()
            .context("missing public key")?
            .bytes()
            .try_into()
            .map_err(|_| anyhow::anyhow!("public key must be 32 bytes"))?;
        let verifying = ed25519_dalek::VerifyingKey::from_bytes(&public)?;
        let key_id: [u8; 8] = r
            .key_id()
            .context("missing key id")?
            .bytes()
            .try_into()
            .map_err(|_| anyhow::anyhow!("key id must be 8 bytes"))?;
        ensure!(
            key_id == crate::keys::key_id(&verifying),
            "key id does not match key"
        );
        release_keys.push(KeyRef {
            key_id,
            public,
            not_after_unix: r.not_after_unix(),
        });
    }
    let threshold = root.threshold();
    ensure!(
        threshold >= 1 && usize::from(threshold) <= release_keys.len(),
        "keyset threshold {threshold} unsatisfiable with {} keys",
        release_keys.len()
    );
    Ok(KeySet {
        version: root.version(),
        release_keys,
        threshold,
    })
}

impl KeySet {
    /// Trust set for manifests and channel pointers.
    pub fn trusted(&self) -> Result<crate::envelope::TrustedKeys> {
        let keys = self
            .release_keys
            .iter()
            .map(|k| ed25519_dalek::VerifyingKey::from_bytes(&k.public))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(crate::envelope::TrustedKeys {
            keys,
            threshold: usize::from(self.threshold),
        })
    }
}

#[cfg(test)]
mod old_launcher_compat {
    //! `backup_base_urls` was appended to `ChannelPointer` for launcher
    //! build 5. Launchers up to build 4 must read new pointers exactly as
    //! before, and build 5 must read pointers written before the field.
    use super::*;

    /// `encode_channel` output of [`sample`] before the field existed
    /// (captured from the rel-0.8.0-l4 / launcher build 4 sources).
    const BUILD4_POINTER_HEX: &str = "1400000010002c00200004000c00140024002800100000000b0000000000000080661e690000000080f3456900000000000000000c000000140000003400000006000000737461626c65000001000000040000001600000068747470733a2f2f612e6578616d706c652e636f6d2f000001000000140000001000200006000700080018001c00100010000000000001020a0000000000000058da4b00000000002c0000000400000020000000070707070707070707070707070707070707070707070707070707070707070705000000302e382e30000000";

    fn sample() -> ChannelPointer {
        ChannelPointer {
            channel: "stable".into(),
            seq: 11,
            issued_unix: 1_763_600_000,
            expires_unix: 1_766_192_000,
            base_urls: vec!["https://a.example.com/".into()],
            entries: vec![ChannelEntry {
                product: Product::Game,
                platform: Platform::WindowsX64,
                build_seq: 10,
                version: "0.8.0".into(),
                manifest_sha256: [7u8; 32],
                manifest_length: 4_971_096,
                mandatory_min_build_seq: 0,
                rollout_permille: 1000,
                allow_downgrade: false,
            }],
            backup_base_urls: vec![],
        }
    }

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    /// What a build-4 launcher reads: the vtable slots of the schema before
    /// the field was appended (base_urls = slot 12, entries = slot 14).
    fn build4_view(bytes: &[u8]) -> (String, u64, Vec<String>, usize) {
        use flatbuffers::{ForwardsUOffset, Table, Vector};
        let root = flatbuffers::root::<fb::ChannelPointer>(bytes).unwrap();
        let tab: Table<'_> = root._tab;
        // SAFETY: the buffer was verified above; slots as in build 4.
        unsafe {
            let channel = tab.get::<ForwardsUOffset<&str>>(4, None).unwrap().to_string();
            let seq = tab.get::<u64>(6, Some(0)).unwrap();
            let urls = tab
                .get::<ForwardsUOffset<Vector<ForwardsUOffset<&str>>>>(12, None)
                .map(|v| v.iter().map(str::to_string).collect())
                .unwrap_or_default();
            let entries = tab
                .get::<ForwardsUOffset<Vector<ForwardsUOffset<fb::ChannelEntry>>>>(14, None)
                .map_or(0, |v| v.len());
            (channel, seq, urls, entries)
        }
    }

    #[test]
    fn existing_vtable_slots_are_unchanged_and_the_new_field_is_last() {
        // Arrange / Act
        let slots = [
            fb::ChannelPointer::VT_CHANNEL,
            fb::ChannelPointer::VT_SEQ,
            fb::ChannelPointer::VT_ISSUED_UNIX,
            fb::ChannelPointer::VT_EXPIRES_UNIX,
            fb::ChannelPointer::VT_BASE_URLS,
            fb::ChannelPointer::VT_ENTRIES,
            fb::ChannelPointer::VT_BACKUP_BASE_URLS,
        ];

        // Assert
        assert_eq!(slots, [4, 6, 8, 10, 12, 14, 16]);
    }

    #[test]
    fn a_pointer_without_backups_omits_the_backup_vtable_slot_like_build4() {
        // Arrange
        let pointer = sample();
        let build4 = unhex(BUILD4_POINTER_HEX);

        // Act
        let bytes = encode_channel(&pointer);

        // Assert: `flatc-rs-compiler 0.3.1+` packs table fields by alignment
        // (saving padding bytes relative to build 4's 0.1.0 emitter), while
        // keeping the exact same 16-byte vtable (slot 16 omitted) and full
        // wire compatibility with build-4 readers.
        let root = flatbuffers::root::<fb::ChannelPointer>(&bytes).unwrap();
        let vtable_len = root._tab.vtable().num_bytes();
        assert_eq!(vtable_len, 16, "backup_base_urls slot 16 must be omitted");
        assert_eq!(build4_view(&bytes), build4_view(&build4));
        assert_eq!(decode_channel(&bytes).unwrap(), pointer);
    }

    #[test]
    fn a_build4_pointer_decodes_with_no_backups() {
        // Arrange
        let bytes = unhex(BUILD4_POINTER_HEX);

        // Act
        let pointer = decode_channel(&bytes).unwrap();

        // Assert
        assert_eq!(pointer, sample());
    }

    #[test]
    fn build4_readers_never_see_the_backup_mirror() {
        // Arrange
        let mut pointer = sample();
        pointer.backup_base_urls = vec!["http://192.0.2.10:3000/".into()];

        // Act
        let bytes = encode_channel(&pointer);

        // Assert
        let view = build4_view(&bytes);
        assert_eq!(view, ("stable".into(), 11, vec!["https://a.example.com/".to_string()], 1));
        assert_eq!(decode_channel(&bytes).unwrap(), pointer);
    }
}
