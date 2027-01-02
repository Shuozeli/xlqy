//! Cross-workspace protocol parity ratchet for `xlqy-wire`.
//!
//! Guards against silent server/client protocol drift:
//! 1. `LOGIN_VERSION` in `xlqy-wire` must match `xlqy3-shared`.
//! 2. Every FlatBuffers `AnyC2s` and `AnyS2c` union tag generated from
//!    `schema/protocol/wrapper.fbs` must be either handled in production
//!    `xlqy-wire` code or explicitly pinned in a shrink-only allowlist.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use xlqy_wire::proto::wrapper::xlqy3::proto::{AnyC2s, AnyS2c};

/// `AnyC2s` tags not yet emitted by `xlqy-wire` (retired or server-test-only).
/// Remove entries as soon as the client wires them up.
const UNHANDLED_C2S_ALLOWLIST: &[&str] = &[
    "C2sQuestAction",
    "C2sDuel",
    "C2sDiscardGold",
    "C2sQuestionCommand",
    "C2sTrustManage",
    "C2sMarry",
    "C2sMarryAccept",
    "C2sDivorce",
    "C2sAscend",
    "C2sRetiredAuctionList",
    "C2sRetiredAuctionBid",
    "C2sRetiredAuctionBuyout",
    "C2sRetiredAuctionCancel",
    "C2sRetiredAuctionSearch",
];

/// `AnyS2c` tags not yet decoded by `xlqy-wire` (retired or unused on client).
/// Remove entries as soon as the client handles them; never silently drop new tags.
const UNHANDLED_S2C_ALLOWLIST: &[&str] = &[
    "S2cQuestResult",
    "S2cDuelResult",
    "S2cQuestionPrompt",
    "S2cQuestionResult",
    "S2cQuestionClosed",
    "S2cQuestionInvitation",
    "S2cVisibleTaskLogDeleted",
    "S2cPlayerRenamed",
    "S2cMarryResult",
    "S2cAscendResult",
    "S2cRetiredAuctionListResult",
    "S2cRetiredAuctionSearchResult",
    "S2cAssistantStatisticsDelta",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("resolve repository root")
}

fn parse_login_version(source: &str, label: &str) -> u32 {
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pub const LOGIN_VERSION: u32 =") {
            let value = rest.trim().trim_end_matches(';').trim();
            return value
                .parse::<u32>()
                .unwrap_or_else(|e| panic!("invalid LOGIN_VERSION in {label}: {value} ({e})"));
        }
    }
    panic!("LOGIN_VERSION constant not found in {label}");
}

fn collect_prod_sources(dir: &Path, out: &mut String) {
    for entry in fs::read_dir(dir).expect("read source directory") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "tests") {
                continue;
            }
            collect_prod_sources(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if stem == "tests" || stem.ends_with("_tests") {
                continue;
            }
            out.push_str(&fs::read_to_string(&path).expect("read Rust source"));
            out.push('\n');
        }
    }
}

fn contains_ident(haystack: &str, ident: &str) -> bool {
    let bytes = haystack.as_bytes();
    let needle = ident.as_bytes();
    let is_ident_char = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut offset = 0;
    while let Some(pos) = haystack[offset..].find(ident) {
        let start = offset + pos;
        let end = start + needle.len();
        let left_ok = start == 0 || !is_ident_char(bytes[start - 1]);
        let right_ok = end == bytes.len() || !is_ident_char(bytes[end]);
        if left_ok && right_ok {
            return true;
        }
        offset = start + 1;
    }
    false
}

#[test]
fn login_version_matches_server_shared() {
    let shared_lib = repo_root().join("server/crates/shared/src/lib.rs");
    let shared_src = fs::read_to_string(&shared_lib).expect("read server/crates/shared/src/lib.rs");
    let shared_version = parse_login_version(&shared_src, "server/crates/shared/src/lib.rs");
    assert_eq!(
        xlqy_wire::LOGIN_VERSION,
        shared_version,
        "xlqy_wire::LOGIN_VERSION must match xlqy3_shared::LOGIN_VERSION"
    );
}

#[test]
fn every_any_s2c_variant_is_explicitly_accounted_for() {
    let mut prod_src = String::new();
    collect_prod_sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut prod_src);

    let allow: BTreeSet<&str> = UNHANDLED_S2C_ALLOWLIST.iter().copied().collect();
    let mut unhandled = Vec::new();
    let mut stale = Vec::new();

    for variant in AnyS2c::ENUM_VALUES {
        if *variant == AnyS2c::NONE {
            continue;
        }
        let name = variant.variant_name().expect("AnyS2c variant name");
        let handled = contains_ident(&prod_src, name);
        let allowlisted = allow.contains(name);
        if !handled && !allowlisted {
            unhandled.push(name);
        } else if handled && allowlisted {
            stale.push(name);
        }
    }

    assert!(
        unhandled.is_empty(),
        "new AnyS2c variants are not handled in xlqy-wire (decode them or explicitly classify): {unhandled:?}"
    );
    assert!(
        stale.is_empty(),
        "remove handled AnyS2c variants from UNHANDLED_S2C_ALLOWLIST: {stale:?}"
    );
}

#[test]
fn every_any_c2s_variant_is_explicitly_accounted_for() {
    let mut prod_src = String::new();
    collect_prod_sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut prod_src);

    let allow: BTreeSet<&str> = UNHANDLED_C2S_ALLOWLIST.iter().copied().collect();
    let mut unhandled = Vec::new();
    let mut stale = Vec::new();

    for variant in AnyC2s::ENUM_VALUES {
        if *variant == AnyC2s::NONE {
            continue;
        }
        let name = variant.variant_name().expect("AnyC2s variant name");
        let handled = contains_ident(&prod_src, name);
        let allowlisted = allow.contains(name);
        if !handled && !allowlisted {
            unhandled.push(name);
        } else if handled && allowlisted {
            stale.push(name);
        }
    }

    assert!(
        unhandled.is_empty(),
        "new AnyC2s variants are not emitted by xlqy-wire (encode them or explicitly classify): {unhandled:?}"
    );
    assert!(
        stale.is_empty(),
        "remove handled AnyC2s variants from UNHANDLED_C2S_ALLOWLIST: {stale:?}"
    );
}
