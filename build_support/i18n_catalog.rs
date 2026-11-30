//! i18n catalog compiler (docs/design/i18n-english.md §3.4).
//!
//! Reads the versioned translation declarations `data/i18n/<locale>/<domain>.json`
//! and validates them fail-closed: unknown schema version, locale, domain,
//! key or status, a missing field, a `source_sha256` that does not hash the
//! source, a placeholder/tag mismatch between source and target, characters
//! outside printable ASCII, duplicate keys, or a source whose placeholders
//! cannot be matched back (two capturing placeholders side by side) all
//! abort the build. Valid entries become a sorted Rust table that the server
//! (`xlqy3-shared`) and the client core (`xlqy-core`) `include!` from
//! `OUT_DIR`; no JSON reaches the runtime or the network.
//!
//! Requires `serde_json` and `i18n_text.rs` (`super::i18n_text`).

#![allow(dead_code)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::i18n_text;

pub const SCHEMA_VERSION: u64 = 1;

/// Locales with translation declarations (Chinese is the source, never a catalog).
pub const LOCALES: &[&str] = &["en"];

/// Translation domains (design §3.4). A file for any other domain fails.
pub const DOMAINS: &[&str] = &[
    "glossary",
    "ui.client",
    "ui.web",
    "ui.launcher",
    "server.messages",
    "items.description",
    "skills.description",
    "tasks.text",
    "dialogue",
    "dialogue.choices",
    "script.messages",
    "script.choice_tables",
    "misc",
];

/// `machine` (LLM output), `reviewed` (human checked), `locked` (human edited;
/// the pipeline never overwrites it).
pub const STATUSES: &[&str] = &["machine", "reviewed", "locked"];

/// Glossary kinds (proper nouns). Other domains leave `kind` empty.
pub const KINDS: &[&str] = &[
    "item", "npc", "monster", "pet", "map", "skill", "task", "school", "term",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub domain: String,
    pub key: String,
    pub source: String,
    pub target: String,
    pub status: String,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalog {
    pub locale: String,
    pub domain: String,
    pub entries: Vec<Entry>,
}

const TOP_LEVEL: &[&str] = &["schema_version", "locale", "domain", "glossary_version", "entries"];
const ENTRY_FIELDS: &[&str] = &[
    "key",
    "source",
    "source_sha256",
    "target",
    "status",
    "kind",
    "note",
    "model",
    "prompt_version",
    "checks",
];

fn string_field<'a>(object: &'a Map<String, Value>, field: &str, at: &str) -> Result<&'a str, String> {
    match object.get(field) {
        Some(Value::String(value)) if !value.is_empty() => Ok(value),
        Some(Value::String(_)) => Err(format!("{at}: field `{field}` is empty")),
        Some(_) => Err(format!("{at}: field `{field}` must be a string")),
        None => Err(format!("{at}: missing field `{field}`")),
    }
}

fn reject_unknown(object: &Map<String, Value>, allowed: &[&str], at: &str) -> Result<(), String> {
    match object.keys().find(|key| !allowed.contains(&key.as_str())) {
        Some(key) => Err(format!("{at}: unknown field `{key}`")),
        None => Ok(()),
    }
}

/// Validate one declaration. `expected_locale`/`expected_domain` come from
/// the file path (`<locale>/<domain>.json`) and must match the content.
pub fn parse_declaration(
    expected_locale: &str,
    expected_domain: &str,
    text: &str,
) -> Result<Catalog, String> {
    let at = format!("{expected_locale}/{expected_domain}.json");
    let value: Value = serde_json::from_str(text).map_err(|e| format!("{at}: invalid JSON: {e}"))?;
    let root = value
        .as_object()
        .ok_or_else(|| format!("{at}: top level must be an object"))?;
    reject_unknown(root, TOP_LEVEL, &at)?;
    match root.get("schema_version").and_then(Value::as_u64) {
        Some(SCHEMA_VERSION) => {}
        Some(other) => return Err(format!("{at}: unsupported schema_version {other}")),
        None => return Err(format!("{at}: missing or non-integer schema_version")),
    }
    let locale = string_field(root, "locale", &at)?;
    if !LOCALES.contains(&locale) || locale != expected_locale {
        return Err(format!("{at}: locale `{locale}` does not match `{expected_locale}`"));
    }
    let domain = string_field(root, "domain", &at)?;
    if !DOMAINS.contains(&domain) {
        return Err(format!("{at}: unknown domain `{domain}`"));
    }
    if domain != expected_domain {
        return Err(format!("{at}: domain `{domain}` does not match the file name"));
    }
    if let Some(version) = root.get("glossary_version") {
        if !version.is_u64() {
            return Err(format!("{at}: glossary_version must be an integer"));
        }
    }
    let entries = root
        .get("entries")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{at}: missing `entries` array"))?;
    let mut keys = BTreeSet::new();
    let mut out = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let at = format!("{at} entry {index}");
        let object = entry
            .as_object()
            .ok_or_else(|| format!("{at}: entry must be an object"))?;
        reject_unknown(object, ENTRY_FIELDS, &at)?;
        let key = string_field(object, "key", &at)?;
        let source = string_field(object, "source", &at)?;
        let digest = string_field(object, "source_sha256", &at)?;
        let target = string_field(object, "target", &at)?;
        let status = string_field(object, "status", &at)?;
        let kind = match object.get("kind") {
            None => "",
            Some(_) => string_field(object, "kind", &at)?,
        };
        if !STATUSES.contains(&status) {
            return Err(format!("{at}: unknown status `{status}`"));
        }
        if !kind.is_empty() && !KINDS.contains(&kind) {
            return Err(format!("{at}: unknown kind `{kind}`"));
        }
        if domain == "glossary" && kind.is_empty() {
            return Err(format!("{at}: glossary entries need a `kind`"));
        }
        if digest != i18n_text::sha256_hex(source) {
            return Err(format!("{at}: source_sha256 does not match source {source:?}"));
        }
        if !keys.insert(key.to_owned()) {
            return Err(format!("{at}: duplicate key {key:?}"));
        }
        if let Some(c) = i18n_text::first_disallowed_char(target) {
            return Err(format!("{at}: target uses {c:?}; only printable ASCII and \\n are allowed"));
        }
        if i18n_text::token_multiset(source) != i18n_text::token_multiset(target) {
            return Err(format!(
                "{at}: placeholders differ: source {:?} target {:?}",
                i18n_text::token_multiset(source),
                i18n_text::token_multiset(target)
            ));
        }
        if i18n_text::has_adjacent_captures(source) {
            return Err(format!("{at}: source has adjacent placeholders and cannot be matched"));
        }
        out.push(Entry {
            domain: domain.to_owned(),
            key: key.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            status: status.to_owned(),
            kind: kind.to_owned(),
        });
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(Catalog {
        locale: locale.to_owned(),
        domain: domain.to_owned(),
        entries: out,
    })
}

/// Every `*.json` declaration under `<root>/<locale>/`, sorted by file name.
/// Any other file in a locale directory fails closed.
pub fn declaration_files(root: &Path) -> Result<Vec<(String, String, PathBuf)>, String> {
    let mut files = Vec::new();
    for locale in LOCALES {
        let dir = root.join(locale);
        if !dir.is_dir() {
            continue;
        }
        let listing = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for item in listing {
            let path = item.map_err(|e| e.to_string())?.path();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| format!("{}: non UTF-8 file name", path.display()))?;
            let domain = name
                .strip_suffix(".json")
                .ok_or_else(|| format!("{}: unexpected file in a catalog directory", path.display()))?;
            files.push(((*locale).to_owned(), domain.to_owned(), path.clone()));
        }
    }
    files.sort();
    Ok(files)
}

/// Load and validate every declaration under `root` (`data/i18n`).
pub fn load_catalogs(root: &Path) -> Result<Vec<Catalog>, String> {
    let mut catalogs = Vec::new();
    for (locale, domain, path) in declaration_files(root)? {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        catalogs.push(parse_declaration(&locale, &domain, &text)?);
    }
    Ok(catalogs)
}

/// Rust source for a sorted `(locale, domain, key)` table restricted to
/// `domains`. The including module defines `CompiledEntry`.
pub fn render_table(catalogs: &[Catalog], domains: &[&str]) -> String {
    let mut rows: Vec<(&str, &Entry)> = catalogs
        .iter()
        .filter(|catalog| domains.contains(&catalog.domain.as_str()))
        .flat_map(|catalog| catalog.entries.iter().map(move |entry| (catalog.locale.as_str(), entry)))
        .collect();
    rows.sort_by(|a, b| (a.0, &a.1.domain, &a.1.key).cmp(&(b.0, &b.1.domain, &b.1.key)));
    let mut out = String::new();
    out.push_str("// @generated by build_support/i18n_catalog.rs from data/i18n. Do not edit.\n");
    out.push_str("pub static ENTRIES: &[CompiledEntry] = &[\n");
    for (locale, entry) in &rows {
        let _ = writeln!(
            out,
            "    CompiledEntry {{ locale: {locale:?}, domain: {:?}, key: {:?}, source: {:?}, target: {:?}, kind: {:?} }},",
            entry.domain, entry.key, entry.source, entry.target, entry.kind
        );
    }
    out.push_str("];\n");
    out.push_str("/// Indices of entries whose source has capturing placeholders.\n");
    out.push_str("pub static TEMPLATES: &[usize] = &[");
    for (index, (_, entry)) in rows.iter().enumerate() {
        let captures = i18n_text::tokens(&entry.source).iter().any(|t| t.captures);
        if captures {
            let _ = write!(out, "{index}, ");
        }
    }
    out.push_str("];\n");
    out
}

/// Build-script entry: validate `data/i18n` (relative to the repository
/// root) and write `<OUT_DIR>/<file_name>` with the entries of `domains`.
/// Panics (failing the build) on any validation error.
pub fn compile_for_build(repo_root: &Path, domains: &[&str], file_name: &str) {
    let root = repo_root.join("data/i18n");
    println!("cargo:rerun-if-changed={}", root.display());
    for locale in LOCALES {
        println!("cargo:rerun-if-changed={}", root.join(locale).display());
    }
    let files = declaration_files(&root).unwrap_or_else(|e| panic!("i18n catalog: {e}"));
    for (_, _, path) in &files {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    let catalogs = load_catalogs(&root).unwrap_or_else(|e| panic!("i18n catalog: {e}"));
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR is required"));
    let source = render_table(&catalogs, domains);
    std::fs::write(out_dir.join(file_name), source).expect("write i18n table");
}
