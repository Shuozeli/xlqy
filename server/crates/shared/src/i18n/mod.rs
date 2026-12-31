//! Server-side localization (docs/design/i18n-english.md, Phase 0).
//!
//! Game logic, the task VM, saves and every comparison keep the Chinese
//! source. Text is localized only at the edge: per recipient when a frame is
//! sent ([`outbound::localize_frame`]) and when the login catalogue is built
//! ([`display_name`]). Translations come from `data/i18n/<locale>/*.json`,
//! validated fail-closed by `build_support/i18n_catalog.rs` at build time and
//! compiled into [`ENTRIES`]; no JSON is read or served at runtime.
//!
//! A missing or outdated entry is not an error: the Chinese source is used
//! and [`missing_total`] counts it per domain (design §3.4).

use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

pub mod dialogue;
pub mod outbound;
pub mod panels;
#[path = "../../../../../build_support/i18n_text.rs"]
pub mod text;

/// One compiled translation (see `build_support/i18n_catalog.rs`).
#[derive(Debug)]
pub struct CompiledEntry {
    pub locale: &'static str,
    pub domain: &'static str,
    /// Stable id or, for source-keyed domains, the Chinese source itself.
    pub key: &'static str,
    /// The Chinese source the translation was made from.
    pub source: &'static str,
    pub target: &'static str,
    /// Glossary kind (`item`, `npc`, ...); empty elsewhere.
    pub kind: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/i18n_server_table.rs"));

/// Presentation language of one session (`Locale` in common.fbs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Locale {
    /// 简体中文: the original text, byte for byte.
    #[default]
    ZhCn,
    En,
}

impl Locale {
    /// Catalog directory name, `None` for the source language.
    pub fn catalog(self) -> Option<&'static str> {
        match self {
            Self::ZhCn => None,
            Self::En => Some("en"),
        }
    }

    pub fn wire_value(self) -> u8 {
        match self {
            Self::ZhCn => 1,
            Self::En => 2,
        }
    }
}

/// The raw `locale` value of `C2sLogin`/`C2sRegister`, resolved at login so
/// an unknown value is refused (`unsupported_locale`) instead of guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RequestedLocale(pub u8);

impl RequestedLocale {
    pub fn of(locale: Locale) -> Self {
        Self(locale.wire_value())
    }

    /// `Unspecified` (0, older clients) and `ZhCn` (1) are Chinese, `En` (2)
    /// is English; anything else is unsupported.
    pub fn resolve(self) -> Option<Locale> {
        match self.0 {
            0 | 1 => Some(Locale::ZhCn),
            2 => Some(Locale::En),
            _ => None,
        }
    }
}

/// The display language of one live connection, shared by the send
/// boundary (the transport writer localizes each frame with [`Self::get`])
/// and the session loop, which changes it on `C2sSetLocale`. A clone shares
/// the same value; a new handle is Chinese.
#[derive(Debug, Clone, Default)]
pub struct SessionLocale(std::sync::Arc<std::sync::atomic::AtomicU8>);

impl SessionLocale {
    pub fn new(locale: Locale) -> Self {
        let handle = Self::default();
        handle.set(locale);
        handle
    }

    pub fn get(&self) -> Locale {
        match self.0.load(Ordering::Acquire) {
            2 => Locale::En,
            _ => Locale::ZhCn,
        }
    }

    pub fn set(&self, locale: Locale) {
        self.0.store(locale.wire_value(), Ordering::Release);
    }
}

/// `LoginFail.reason` for a locale the server does not know.
pub const UNSUPPORTED_LOCALE: &str = "unsupported_locale";

const COUNTED_DOMAINS: &[&str] = &[
    "glossary",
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

static MISSING: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];

fn domain_index(domain: &str) -> Option<usize> {
    COUNTED_DOMAINS.iter().position(|known| *known == domain)
}

/// Record a Chinese fallback (`i18n_missing_total{domain}`).
pub fn record_missing(domain: &str) {
    if let Some(index) = domain_index(domain) {
        MISSING[index].fetch_add(1, Ordering::Relaxed);
    }
}

/// Fallbacks counted for `domain` since start.
pub fn missing_total(domain: &str) -> u64 {
    domain_index(domain).map_or(0, |index| MISSING[index].load(Ordering::Relaxed))
}

/// The compiled entry for `(locale, domain, key)`.
pub fn lookup(locale: Locale, domain: &str, key: &str) -> Option<&'static CompiledEntry> {
    let catalog = locale.catalog()?;
    ENTRIES
        .binary_search_by(|entry| (entry.locale, entry.domain, entry.key).cmp(&(catalog, domain, key)))
        .ok()
        .map(|index| &ENTRIES[index])
}

/// Translation of `source` in a source-keyed domain. Chinese sessions get
/// `source` unchanged; a missing or outdated entry falls back to `source` and
/// is counted.
pub fn translate<'a>(locale: Locale, domain: &str, key: &str, source: &'a str) -> Cow<'a, str> {
    if locale.catalog().is_none() {
        return Cow::Borrowed(source);
    }
    match lookup(locale, domain, key) {
        Some(entry) if entry.source == source => Cow::Borrowed(entry.target),
        _ => {
            record_missing(domain);
            Cow::Borrowed(source)
        }
    }
}

/// Localize `formatted`, the Chinese output of the format template `template`
/// (the key). The arguments are recovered from `formatted` and placed into
/// the translated template; anything that does not fit falls back to
/// `formatted` and is counted.
pub fn localize_template(locale: Locale, domain: &str, template: &str, formatted: String) -> String {
    if locale.catalog().is_none() {
        return formatted;
    }
    let localized = lookup(locale, domain, template)
        .filter(|entry| entry.source == template)
        .and_then(|entry| render_entry(locale, entry, &formatted));
    match localized {
        Some(text) => text,
        None => {
            record_missing(domain);
            formatted
        }
    }
}

/// Domains whose entries may appear as server system chat text.
const SYSTEM_TEXT_DOMAINS: &[&str] = &["server.messages", "script.messages"];

/// Localize a finished system text for one recipient: an exact entry first,
/// then the format templates of [`SYSTEM_TEXT_DOMAINS`]. `None` means no
/// entry matched (the caller keeps the Chinese text; the miss is counted).
pub fn localize_system_text(locale: Locale, text_value: &str) -> Option<String> {
    locale.catalog()?;
    let localized = system_text_match(locale, text_value);
    if localized.is_none() {
        record_missing("server.messages");
    }
    localized
}

/// [`localize_system_text`] without counting a miss.
pub fn system_text_match(locale: Locale, text_value: &str) -> Option<String> {
    let catalog = locale.catalog()?;
    for domain in SYSTEM_TEXT_DOMAINS {
        if let Some(entry) = lookup(locale, domain, text_value) {
            if entry.source == text_value {
                return Some(entry.target.to_owned());
            }
        }
    }
    for &index in ordered_templates() {
        let entry = &ENTRIES[index];
        if entry.locale != catalog || !SYSTEM_TEXT_DOMAINS.contains(&entry.domain) {
            continue;
        }
        if let Some(rendered) = render_entry(locale, entry, text_value) {
            return Some(rendered);
        }
    }
    None
}

/// Render the translation of a template entry with the values recovered
/// from `formatted`. Values of server-code templates that are identity names
/// ([`ARGUMENT_KINDS`]: item, monster, map, ...) are shown through the
/// glossary (P2.1 runtime substitution). Script templates (`script.messages`)
/// format `%s` with the acting player's name only (`SendMsgToWorld`), so
/// their values are never substituted.
fn render_entry(locale: Locale, entry: &CompiledEntry, formatted: &str) -> Option<String> {
    let values = text::match_template(entry.source, formatted)?;
    if entry.domain == "script.messages" {
        return text::render_template(entry.source, entry.target, &values);
    }
    let shown: Vec<Cow<str>> = values
        .iter()
        .map(|value| {
            if text::contains_cjk(value) {
                argument_display_names(locale, value).unwrap_or_else(|| {
                    // A server message composed into another (the 通天塔
                    // page's 扫荡 line): translated on its own. A value is
                    // shorter than the text it came from, so this ends.
                    system_text_match(locale, value)
                        .map_or(Cow::Borrowed(*value), |nested| Cow::Owned(nested_sentence(value, nested)))
                })
            } else {
                Cow::Borrowed(*value)
            }
        })
        .collect();
    let shown: Vec<&str> = shown.iter().map(|value| value.as_ref()).collect();
    text::render_template(entry.source, entry.target, &shown)
}

/// A composed message keeps the punctuation of the text around it: the
/// translation of a Chinese clause without a full stop drops its own.
fn nested_sentence(source: &str, mut translated: String) -> String {
    if !source.ends_with(['。', '！', '？', '.']) && translated.ends_with('.') {
        translated.pop();
    }
    translated
}

/// Glossary kinds substituted inside message arguments. Person names (`npc`)
/// are left out: a player may be named like an NPC (`王五`), and argument
/// slots such as a killer's name carry player names too.
const ARGUMENT_KINDS: &[&str] = &["item", "monster", "map", "skill", "pet", "task"];

/// Display name of a message argument: a glossary name of an
/// [`ARGUMENT_KINDS`] kind, or a data-declared `misc` name.
fn argument_display_name(locale: Locale, value: &str) -> Option<&'static str> {
    lookup(locale, "glossary", value)
        .filter(|entry| entry.source == value && ARGUMENT_KINDS.contains(&entry.kind))
        .or_else(|| lookup(locale, "misc", value).filter(|entry| entry.source == value))
        .map(|entry| entry.target)
}

/// [`argument_display_name`], also for a number of them (`甲×3`), an
/// attribute with its value (`暴击率 +5%`), a place (`[武当山 (12, 34)]`) and
/// an amount of money (`12万5千`, `3千钱`).
fn argument_part(locale: Locale, value: &str) -> Option<Cow<'static, str>> {
    if let Some(name) = argument_display_name(locale, value) {
        return Some(Cow::Borrowed(name));
    }
    if let Some((name, count)) = value.rsplit_once('×') {
        let counted = !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit());
        let name = argument_display_name(locale, name.trim()).filter(|_| counted)?;
        return Some(Cow::Owned(format!("{name} x{count}")));
    }
    if let Some((label, bonus)) = value.split_once(" +") {
        let label = argument_display_name(locale, label).filter(|_| bonus.is_ascii())?;
        return Some(Cow::Owned(format!("{label} +{bonus}")));
    }
    if let Some((map, at)) = value.strip_prefix('[').and_then(|place| place.split_once(" (")) {
        let map = argument_display_name(locale, map).filter(|_| at.is_ascii())?;
        return Some(Cow::Owned(format!("[{map} ({at}")));
    }
    let bare = value.trim_end_matches('钱').trim_end();
    let amount = crate::v3::currency::parse_money_zh(bare)?;
    let unit = if bare.len() < value.len() { " coins" } else { "" };
    Some(Cow::Owned(format!("{}{unit}", crate::v3::currency::format_money_commas(amount))))
}

/// [`argument_part`], also for a list (`甲、乙×2`). A list with any other
/// text in it is left alone.
fn argument_display_names(locale: Locale, value: &str) -> Option<Cow<'static, str>> {
    if let Some(shown) = argument_part(locale, value) {
        return Some(shown);
    }
    if !value.contains('、') {
        return None;
    }
    value
        .split('、')
        .map(|part| argument_part(locale, part))
        .collect::<Option<Vec<_>>>()
        .map(|parts| Cow::Owned(parts.join(", ")))
}

/// Templates tried against a finished text, most specific first (the most
/// Chinese literal text outside placeholders). Templates with fewer than two
/// literal hanzi (`{}级`) would match unrelated text and are never tried.
fn ordered_templates() -> &'static [usize] {
    static ORDER: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();
    ORDER.get_or_init(|| {
        let mut order: Vec<usize> = TEMPLATES
            .iter()
            .copied()
            .filter(|&index| literal_hanzi(ENTRIES[index].source) >= 2)
            .collect();
        // Ties go to the longer literal text: `拾取了{subject}×{}` before
        // `拾取了{subject}`, whose capture would swallow the `×3`.
        order.sort_by_key(|&index| {
            let source = ENTRIES[index].source;
            (std::cmp::Reverse(literal_hanzi(source)), std::cmp::Reverse(literal_chars(source)))
        });
        order
    })
}

/// Characters of `template` outside its capturing placeholders.
fn literal_chars(template: &str) -> usize {
    let mut count = 0;
    let mut cursor = 0;
    for token in text::tokens(template).into_iter().filter(|t| t.captures) {
        count += template[cursor..token.start].chars().count();
        cursor = token.end;
    }
    count + template[cursor..].chars().count()
}

/// Hanzi of `template` outside its capturing placeholders.
pub fn literal_hanzi(template: &str) -> usize {
    let mut count = 0;
    let mut cursor = 0;
    for token in text::tokens(template).into_iter().filter(|t| t.captures) {
        count += hanzi(&template[cursor..token.start]);
        cursor = token.end;
    }
    count + hanzi(&template[cursor..])
}

fn hanzi(text: &str) -> usize {
    text.chars().filter(|&c| text::contains_cjk(c.encode_utf8(&mut [0; 4]))).count()
}

/// Display name of an identity name (item, NPC, skill, ...): the glossary
/// first, then the data-declared names of `misc` (equipment lines,
/// gathering resources, flowers, ...).
pub fn display_name(locale: Locale, name: &str) -> Option<&'static str> {
    ["glossary", "misc"].iter().find_map(|domain| {
        lookup(locale, domain, name)
            .filter(|entry| entry.source == name)
            .map(|entry| entry.target)
    })
}

/// Every glossary source name of `kind` (`task`, `npc`, ...) with a
/// translation in `locale`; empty for Chinese.
pub fn glossary_names(locale: Locale, kind: &'static str) -> impl Iterator<Item = &'static str> {
    let catalog = locale.catalog();
    ENTRIES
        .iter()
        .filter(move |entry| {
            Some(entry.locale) == catalog && entry.domain == "glossary" && entry.kind == kind
        })
        .map(|entry| entry.source)
}

/// The `S2cCatalogue.display_names` table for a session: every name of
/// `names` with a translation. Chinese sessions get `None` so their catalogue
/// stays byte-identical; each untranslated name is counted once.
pub fn display_name_table<'a>(
    locale: Locale,
    names: impl IntoIterator<Item = &'a str>,
) -> Option<Vec<(String, String)>> {
    locale.catalog()?;
    let mut seen = std::collections::BTreeSet::new();
    let mut pairs = Vec::new();
    for name in names {
        if name.is_empty() || !seen.insert(name) {
            continue;
        }
        match display_name(locale, name) {
            Some(display) => pairs.push((name.to_owned(), display.to_owned())),
            None => record_missing("glossary"),
        }
    }
    Some(pairs)
}

/// Mark a user-facing server string with its Chinese literal as the key
/// (gettext style; `tools/i18n` extracts every `tr!` literal into the
/// `server.messages` domain).
///
/// - `tr!("体力不足")` is the `&'static str` itself.
/// - `tr!("你被『{}』杀死了", name)` is `format!` of the Chinese template;
///   `tr!(fmt "...{name}...")` formats with inline captures only.
///
/// Both stay Chinese for logic and saves; the send boundary
/// ([`outbound::localize_frame`]) translates them per recipient.
/// - `tr!(in locale; "模板{}", value)` localizes immediately for a known
///   recipient locale (Chinese output is `format!` byte for byte).
#[macro_export]
macro_rules! tr {
    (in $locale:expr; $source:literal $($rest:tt)*) => {
        $crate::i18n::localize_template(
            $locale,
            "server.messages",
            $source,
            ::std::format!($source $($rest)*),
        )
    };
    (fmt $source:literal) => {
        ::std::format!($source)
    };
    ($source:literal) => {
        $source
    };
    ($source:literal, $($rest:tt)*) => {
        ::std::format!($source, $($rest)*)
    };
}

#[cfg(test)]
mod phase1_tests;
#[cfg(test)]
mod phase2_tests;
#[cfg(test)]
mod panels_tests;
#[cfg(test)]
mod phase3_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tower_tests;
#[cfg(test)]
mod v3_tests;
