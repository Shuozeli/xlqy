//! The i18n catalog compiler fails closed (docs/design/i18n-english.md §3.4):
//! every malformed declaration aborts the build instead of shipping a partial
//! or untyped table.

#[path = "../../../../build_support/i18n_catalog.rs"]
mod i18n_catalog;
#[path = "../../../../build_support/i18n_text.rs"]
mod i18n_text;

use i18n_catalog::parse_declaration;

fn entry(source: &str, target: &str) -> String {
    format!(
        r#"{{"key":{source:?},"source":{source:?},"source_sha256":"{}","target":{target:?},"status":"machine"}}"#,
        i18n_text::sha256_hex(source)
    )
}

fn declaration(version: u64, domain: &str, entries: &[String]) -> String {
    format!(
        r#"{{"schema_version":{version},"locale":"en","domain":"{domain}","entries":[{}]}}"#,
        entries.join(",")
    )
}

#[test]
fn valid_declaration_compiles_sorted_entries() {
    // Arrange
    let text = declaration(
        1,
        "server.messages",
        &[
            entry("体力不足", "Not enough stamina."),
            entry("获得{}金币", "Got {} gold."),
        ],
    );

    // Act
    let catalog = parse_declaration("en", "server.messages", &text).expect("valid");

    // Assert
    let keys: Vec<_> = catalog.entries.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(keys, vec!["体力不足", "获得{}金币"]);
}

#[test]
fn unknown_schema_version_is_rejected() {
    // Arrange
    let text = declaration(2, "server.messages", &[entry("体力不足", "No stamina.")]);

    // Act
    let result = parse_declaration("en", "server.messages", &text);

    // Assert
    assert!(result.unwrap_err().contains("unsupported schema_version 2"));
}

#[test]
fn missing_field_is_rejected() {
    // Arrange
    let text = r#"{"schema_version":1,"locale":"en","domain":"misc","entries":[{"key":"a","source":"甲","target":"A","status":"machine"}]}"#;

    // Act
    let result = parse_declaration("en", "misc", text);

    // Assert
    assert!(result
        .unwrap_err()
        .contains("missing field `source_sha256`"));
}

#[test]
fn unknown_field_is_rejected() {
    // Arrange
    let text = r#"{"schema_version":1,"locale":"en","domain":"misc","fallback":true,"entries":[]}"#;

    // Act
    let result = parse_declaration("en", "misc", text);

    // Assert
    assert!(result.unwrap_err().contains("unknown field `fallback`"));
}

#[test]
fn domain_must_match_the_file_name() {
    // Arrange
    let text = declaration(1, "misc", &[]);

    // Act
    let result = parse_declaration("en", "dialogue", &text);

    // Assert
    assert!(result.unwrap_err().contains("does not match the file name"));
}

#[test]
fn wrong_source_hash_is_rejected() {
    // Arrange
    let text = declaration(1, "misc", &[entry("甲", "A")])
        .replace(&i18n_text::sha256_hex("甲"), &"0".repeat(64));

    // Act
    let result = parse_declaration("en", "misc", &text);

    // Assert
    assert!(result.unwrap_err().contains("source_sha256 does not match"));
}

#[test]
fn placeholder_mismatch_is_rejected() {
    // Arrange
    let text = declaration(1, "misc", &[entry("获得{}金币", "Got gold.")]);

    // Act
    let result = parse_declaration("en", "misc", &text);

    // Assert
    assert!(result.unwrap_err().contains("placeholders differ"));
}

#[test]
fn tag_mismatch_is_rejected() {
    // Arrange
    let text = declaration(1, "misc", &[entry("<color=255,0,0>危险</color>", "Danger")]);

    // Act
    let result = parse_declaration("en", "misc", &text);

    // Assert
    assert!(result.unwrap_err().contains("placeholders differ"));
}

#[test]
fn non_ascii_target_is_rejected() {
    // Arrange
    let text = declaration(1, "misc", &[entry("省略", "Wait…")]);

    // Act
    let result = parse_declaration("en", "misc", &text);

    // Assert
    assert!(result.unwrap_err().contains("only printable ASCII"));
}

#[test]
fn leftover_chinese_target_is_rejected() {
    // Arrange
    let text = declaration(1, "misc", &[entry("背包", "背包 Bag")]);

    // Act
    let result = parse_declaration("en", "misc", &text);

    // Assert
    assert!(result.unwrap_err().contains("only printable ASCII"));
}

#[test]
fn duplicate_keys_are_rejected() {
    // Arrange
    let text = declaration(1, "misc", &[entry("甲", "A"), entry("甲", "B")]);

    // Act
    let result = parse_declaration("en", "misc", &text);

    // Assert
    assert!(result.unwrap_err().contains("duplicate key"));
}

#[test]
fn unknown_status_is_rejected() {
    // Arrange
    let text = declaration(1, "misc", &[entry("甲", "A")]).replace("machine", "guessed");

    // Act
    let result = parse_declaration("en", "misc", &text);

    // Assert
    assert!(result.unwrap_err().contains("unknown status"));
}

#[test]
fn glossary_entries_need_a_kind() {
    // Arrange
    let text = declaration(1, "glossary", &[entry("金创药", "Wound Salve")]);

    // Act
    let result = parse_declaration("en", "glossary", &text);

    // Assert
    assert!(result.unwrap_err().contains("need a `kind`"));
}

#[test]
fn adjacent_placeholders_are_rejected() {
    // Arrange
    let text = declaration(1, "misc", &[entry("{}{}", "{} {}")]);

    // Act
    let result = parse_declaration("en", "misc", &text);

    // Assert
    assert!(result.unwrap_err().contains("adjacent placeholders"));
}

#[test]
fn checked_in_declarations_are_valid() {
    // Arrange
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/i18n");

    // Act
    let catalogs = i18n_catalog::load_catalogs(&root).expect("data/i18n declarations");

    // Assert
    assert!(catalogs.iter().any(|c| c.domain == "glossary"));
}

#[test]
fn sha256_matches_the_reference_digest() {
    // Arrange
    let text = "abc";

    // Act
    let digest = i18n_text::sha256_hex(text);

    // Assert
    assert_eq!(
        digest,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn templates_round_trip_reordered_named_arguments() {
    // Arrange
    let source = "{who}在{map}出现了";
    let target = "{who} appeared in {map}";

    // Act
    let values = i18n_text::match_template(source, "张三在杭州出现了").expect("match");
    let rendered = i18n_text::render_template(source, target, &values);

    // Assert
    assert_eq!(rendered.as_deref(), Some("张三 appeared in 杭州"));
}

#[test]
fn template_does_not_match_foreign_text() {
    // Arrange
    let source = "获得{}金币";

    // Act
    let values = i18n_text::match_template(source, "失去100金币");

    // Assert
    assert!(values.is_none());
}
