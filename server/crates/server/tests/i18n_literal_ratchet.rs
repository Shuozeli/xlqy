//! i18n ratchet (docs/design/i18n-english.md §2 rule 4): every bare Chinese
//! string literal in production server code is either wrapped in
//! `xlqy3_shared::tr!` (translated per recipient at the send boundary) or
//! listed in `data/i18n/literal_allowlist/server.tsv` (identity keys such as
//! item, NPC and map names, and display text not wrapped yet). The list may
//! only shrink; regenerate it with `XLQY_I18N_BLESS=1 cargo test --release
//! -p xlqy3-server --test i18n_literal_ratchet` after wrapping strings.

#[path = "../../../../build_support/i18n_literals.rs"]
mod i18n_literals;

use std::path::Path;

const ROOTS: &[&str] = &["server/crates/server/src", "server/crates/shared/src"];

#[test]
fn bare_chinese_literals_only_shrink() {
    // Arrange
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let allowlist = repo.join("data/i18n/literal_allowlist/server.tsv");

    // Act / Assert
    i18n_literals::check(&repo, ROOTS, &allowlist);
}

#[test]
fn tr_marked_server_messages_are_not_bare() {
    // Arrange
    let source = r#"
fn refuse() -> &'static str { xlqy3_shared::tr!("体力不足") }
fn killed(name: &str) -> String { xlqy3_shared::tr!("你被『{}』杀死了", name) }
fn now(locale: Locale) -> String { tr!(in locale; "获得{}金币", 5) }
fn key() -> &'static str { "金创药" }
"#;

    // Act
    let bare = i18n_literals::bare_literals(source);

    // Assert
    assert_eq!(bare, vec!["金创药"]);
}

#[test]
fn allowlist_round_trips_escaped_literals() {
    // Arrange
    let mut census = i18n_literals::Census::new();
    census.insert(("a.rs".into(), "第一行\n第二\t列".into()), 2);

    // Act
    let parsed = i18n_literals::parse_allowlist(&i18n_literals::render_allowlist(&census));

    // Assert
    assert_eq!(parsed, census);
}

#[test]
fn new_and_stale_literals_are_both_reported() {
    // Arrange
    let mut allowed = i18n_literals::Census::new();
    allowed.insert(("a.rs".into(), "旧".into()), 1);
    let mut current = i18n_literals::Census::new();
    current.insert(("a.rs".into(), "新".into()), 1);

    // Act
    let (grown, stale) = i18n_literals::compare(&current, &allowed);

    // Assert
    assert_eq!((grown.len(), stale.len()), (1, 1));
}
