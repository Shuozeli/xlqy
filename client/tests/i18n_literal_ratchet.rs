//! i18n ratchet (docs/design/i18n-english.md §2 rule 4): every bare Chinese
//! string literal in production client code is either wrapped in
//! `xlqy_core::i18n::tr`/`tr_ui`/`tr_format` or listed in
//! `data/i18n/literal_allowlist/client.tsv`. The list may only shrink;
//! regenerate it with `XLQY_I18N_BLESS=1 cargo test --release --test
//! i18n_literal_ratchet` after wrapping strings.

#[path = "../../build_support/i18n_literals.rs"]
mod i18n_literals;

use std::path::Path;

const ROOTS: &[&str] = &[
    "client/src",
    "client/crates/core/src",
    "client/crates/app/src",
    "client/crates/movement/src",
    "client/crates/wire/src",
    "client/crates/web-facade/src",
];

#[test]
fn bare_chinese_literals_only_shrink() {
    // Arrange
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let allowlist = repo.join("data/i18n/literal_allowlist/client.tsv");

    // Act / Assert
    i18n_literals::check(&repo, ROOTS, &allowlist);
}

#[test]
fn wrapped_commented_and_test_only_literals_are_not_bare() {
    // Arrange
    let source = r#####"
fn label() -> &'static str { xlqy_core::i18n::tr_ui("确定") }
// let x = "注释";
fn bare() -> &'static str { "背包" }
fn raw() -> &'static str { r#"原始"# }
#[cfg(test)]
mod tests { fn t() { let _ = "测试"; } }
fn formatted(n: u32) -> String { tr_format(locale, "剩余{}次", format!("剩余{}次", n)) }
"#####;

    // Act
    let bare = i18n_literals::bare_literals(source);

    // Assert: the inner format! argument of tr_format is the Chinese output
    // and is counted once; the key itself is wrapped.
    assert_eq!(bare, vec!["背包", "原始", "剩余{}次"]);
}
