//! Client-side localization (docs/design/i18n-english.md, Phase 0), shared
//! by the Bevy client and the web facade.
//!
//! - [`tr`]: UI chrome strings keyed by their Chinese literal (domains
//!   `ui.client` and `ui.web`), compiled from the `data/i18n/<locale>/ui.*`
//!   declarations at build time (`build.rs`). Chinese returns the literal itself.
//! - [`DisplayNames`]: the per-session name table the server sends in
//!   `S2cCatalogue.display_names` (items, NPCs). Identity names stay Chinese
//!   in every model and message; only presentation calls `display`.
//!
//! A missing or outdated translation shows the Chinese source and is counted
//! ([`missing_total`]); it is never an error.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::RwLock;

#[path = "../../../../../build_support/i18n_text.rs"]
pub mod text;

/// One compiled translation (see `build_support/i18n_catalog.rs`).
#[derive(Debug)]
pub struct CompiledEntry {
    pub locale: &'static str,
    pub domain: &'static str,
    pub key: &'static str,
    pub source: &'static str,
    pub target: &'static str,
    pub kind: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/i18n_client_table.rs"));

/// Presentation language (`Locale` in common.fbs). Chinese is the default
/// and what every client sent before i18n.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Locale {
    #[default]
    ZhCn,
    En,
}

impl Locale {
    /// Wire value of the generated `Locale` enum (`ZhCn = 1`, `En = 2`).
    pub fn wire_value(self) -> u8 {
        match self {
            Self::ZhCn => 1,
            Self::En => 2,
        }
    }

    /// Stored preference / launcher argument spelling.
    pub fn code(self) -> &'static str {
        match self {
            Self::ZhCn => "zh",
            Self::En => "en",
        }
    }

    /// Parse a stored preference (`zh`, `en`) or a BCP 47 tag (`zh-CN`,
    /// `en-US`). Anything else is `None`: callers keep their default.
    pub fn from_code(code: &str) -> Option<Self> {
        let primary = code.trim().split(['-', '_']).next()?.to_ascii_lowercase();
        match primary.as_str() {
            "zh" => Some(Self::ZhCn),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    fn catalog(self) -> Option<&'static str> {
        match self {
            Self::ZhCn => None,
            Self::En => Some("en"),
        }
    }
}

const UI_DOMAINS: &[&str] = &["ui.client", "ui.web"];
/// Web page text (`t()` / `tf()` of the web companion) prefers its own wording.
const PAGE_DOMAINS: &[&str] = &["ui.web", "ui.client"];

static MISSING: AtomicU64 = AtomicU64::new(0);

/// UI strings shown in Chinese for lack of a translation since start.
pub fn missing_total() -> u64 {
    MISSING.load(Ordering::Relaxed)
}

fn lookup(catalog: &str, domain: &str, key: &str) -> Option<&'static CompiledEntry> {
    ENTRIES
        .binary_search_by(|entry| (entry.locale, entry.domain, entry.key).cmp(&(catalog, domain, key)))
        .ok()
        .map(|index| &ENTRIES[index])
}

/// The UI string `source` (its Chinese literal is the key) in `locale`.
pub fn tr(locale: Locale, source: &str) -> &str {
    tr_in(UI_DOMAINS, locale, source)
}

/// [`tr`] for web page text: `ui.web` wording first, then `ui.client`.
pub fn tr_page(locale: Locale, source: &str) -> &str {
    tr_in(PAGE_DOMAINS, locale, source)
}

fn tr_in<'a>(domains: &[&str], locale: Locale, source: &'a str) -> &'a str {
    let Some(catalog) = locale.catalog() else {
        return source;
    };
    let found = domains
        .iter()
        .find_map(|domain| lookup(catalog, domain, source))
        .filter(|entry| entry.source == source);
    match found {
        Some(entry) => entry.target,
        None => {
            MISSING.fetch_add(1, Ordering::Relaxed);
            source
        }
    }
}

/// `formatted` (the Chinese output of the format template `template`) in
/// `locale`: the arguments are recovered and placed into the translation.
pub fn tr_format(locale: Locale, template: &str, formatted: String) -> String {
    let Some(catalog) = locale.catalog() else {
        return formatted;
    };
    let localized = UI_DOMAINS
        .iter()
        .find_map(|domain| lookup(catalog, domain, template))
        .filter(|entry| entry.source == template)
        .and_then(|entry| {
            let values = text::match_template(entry.source, &formatted)?;
            text::render_template(entry.source, entry.target, &values)
        });
    localized.unwrap_or_else(|| {
        MISSING.fetch_add(1, Ordering::Relaxed);
        formatted
    })
}

/// A template with TS-style `${expr}` (or Rust `{}`) placeholders filled
/// with `values` (in source placeholder order), translated in `locale`.
/// Chinese, or a missing entry, fills the source template itself, so the
/// Chinese output equals the original template literal.
pub fn tr_template(locale: Locale, source: &str, values: &[&str]) -> String {
    let translated = locale.catalog().and_then(|catalog| {
        PAGE_DOMAINS
            .iter()
            .find_map(|domain| lookup(catalog, domain, source))
            .filter(|entry| entry.source == source)
    });
    if locale.catalog().is_some() && translated.is_none() {
        MISSING.fetch_add(1, Ordering::Relaxed);
    }
    let target = translated.map_or(source, |entry| entry.target);
    text::render_template(source, target, values)
        .or_else(|| text::render_template(source, source, values))
        .unwrap_or_else(|| source.to_owned())
}

static UI_LOCALE: AtomicU8 = AtomicU8::new(0);

/// Select the UI language of this process (the Bevy client has one session).
pub fn set_ui_locale(locale: Locale) {
    UI_LOCALE.store(locale.wire_value(), Ordering::Relaxed);
}

thread_local! {
    static THREAD_UI_LOCALE: std::cell::Cell<Option<Locale>> = const { std::cell::Cell::new(None) };
}

/// Override the UI language for the current thread only (`None` clears it).
/// The web facade uses this (a page is one WASM thread), and tests use
/// [`with_ui_locale`] so parallel tests never see each other's language.
pub fn set_thread_ui_locale(locale: Option<Locale>) {
    THREAD_UI_LOCALE.with(|cell| cell.set(locale));
}

/// Run `f` with the UI language of this thread set to `locale`.
pub fn with_ui_locale<R>(locale: Locale, f: impl FnOnce() -> R) -> R {
    let previous = THREAD_UI_LOCALE.with(|cell| cell.replace(Some(locale)));
    let result = f();
    THREAD_UI_LOCALE.with(|cell| cell.set(previous));
    result
}

pub fn ui_locale() -> Locale {
    if let Some(locale) = THREAD_UI_LOCALE.with(std::cell::Cell::get) {
        return locale;
    }
    match UI_LOCALE.load(Ordering::Relaxed) {
        2 => Locale::En,
        _ => Locale::ZhCn,
    }
}

/// [`tr`] in the process UI locale.
pub fn tr_ui(source: &str) -> &str {
    tr(ui_locale(), source)
}

/// Mark a client UI string with its Chinese literal as the key (gettext
/// style; `tools/i18n` extracts every `tr!` literal into `ui.client`) and
/// localize it in the process UI locale ([`ui_locale`]).
///
/// - `tr!("确定")` is [`tr_ui`]: the literal itself in Chinese.
/// - `tr!("{}级", level)` / `tr!(fmt "输入「{prompt}」")` format the Chinese
///   template, then [`tr_format`] places the values into the translation.
///
/// Chinese output is byte for byte what the bare literal / `format!` gave.
#[macro_export]
macro_rules! tr {
    (fmt $source:literal) => {
        $crate::i18n::tr_format($crate::i18n::ui_locale(), $source, ::std::format!($source))
    };
    ($source:literal) => {
        $crate::i18n::tr_ui($source)
    };
    ($source:literal, $($rest:tt)*) => {
        $crate::i18n::tr_format(
            $crate::i18n::ui_locale(),
            $source,
            ::std::format!($source, $($rest)*),
        )
    };
}

/// Identity name -> display name for one session (`S2cCatalogue.display_names`).
/// Empty for Chinese sessions, so `display` returns the name itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisplayNames {
    names: HashMap<String, String>,
}

impl DisplayNames {
    pub fn from_pairs(pairs: impl IntoIterator<Item = (String, String)>) -> Self {
        Self {
            names: pairs
                .into_iter()
                .filter(|(source, display)| !source.is_empty() && !display.is_empty())
                .collect(),
        }
    }

    /// The display text of an identity name (the name itself when absent).
    pub fn display<'a>(&'a self, name: &'a str) -> &'a str {
        self.names.get(name).map_or(name, String::as_str)
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

static ACTIVE_NAMES: RwLock<Option<DisplayNames>> = RwLock::new(None);
static ACTIVE_NAMES_VERSION: AtomicU64 = AtomicU64::new(0);

/// Changes with every name table; `None` while names are shown as they are.
pub fn display_names_version() -> Option<u64> {
    let slot = ACTIVE_NAMES.read().unwrap_or_else(|poison| poison.into_inner());
    slot.as_ref().map(|_| ACTIVE_NAMES_VERSION.load(Ordering::Relaxed))
}

/// Replace the process name table (Bevy client: each login catalogue).
pub fn install_display_names(names: DisplayNames) {
    let mut slot = ACTIVE_NAMES.write().unwrap_or_else(|poison| poison.into_inner());
    ACTIVE_NAMES_VERSION.fetch_add(1, Ordering::Relaxed);
    *slot = (!names.is_empty()).then_some(names);
}

/// The display text of an identity name in the process name table.
pub fn display_name(name: &str) -> String {
    let slot = ACTIVE_NAMES.read().unwrap_or_else(|poison| poison.into_inner());
    match slot.as_ref() {
        Some(names) => names.display(name).to_owned(),
        None => name.to_owned(),
    }
}

/// [`display_name`] with the count when there is more than one: `名称×3`,
/// `Name x3` in English.
pub fn counted_name(name: &str, count: u64) -> String {
    let shown = display_name(name);
    match (count, ui_locale()) {
        (0 | 1, _) => shown,
        (_, Locale::ZhCn) => format!("{shown}×{count}"),
        (_, Locale::En) => format!("{shown} x{count}"),
    }
}

/// An attribute line of a 3.0 item: `暴击率 +5%`, `★ 天生：暴击率 +5%` or
/// `24h 五行专精 +8%`. The attribute's name goes through the name table.
pub fn display_stat_line(line: &str) -> String {
    stat_line_with(line, display_name)
}

/// What stands before a random attribute of a piece: a golden one, any other.
pub const INNATE_LEADS: [&str; 2] = ["★ 天生：", "• 天生："];

fn stat_line_with(line: &str, shown: impl Fn(&str) -> String) -> String {
    let (lead, rest) = INNATE_LEADS
        .into_iter()
        .find_map(|lead| Some((tr_ui(lead), line.strip_prefix(lead)?)))
        .or_else(|| Some(("24h ", line.strip_prefix("24h ")?)))
        .unwrap_or(("", line));
    match rest.split_once(" +") {
        Some((name, bonus)) => format!("{lead}{} +{bonus}", shown(name)),
        None => format!("{lead}{}", shown(rest)),
    }
}

/// Whether what the player typed (in small letters) is in the name, as it is
/// stored or as it is shown.
pub fn name_matches(name: &str, typed: &str) -> bool {
    matches_with(name, typed, display_name)
}

fn matches_with(name: &str, typed: &str, shown: impl Fn(&str) -> String) -> bool {
    name.to_lowercase().contains(typed)
        || stat_line_with(name, shown).to_lowercase().contains(typed)
}

/// A Chinese label that is either a glossary name (skill, item, NPC, map:
/// shown through the session name table) or a UI string (`ui.client`).
/// Identity keys stay Chinese; this is for display only.
pub fn display_label(source: &str) -> String {
    let name = display_name(source);
    if name != source {
        return name;
    }
    tr_ui(source).to_owned()
}

#[cfg(test)]
mod phase1_tests;
#[cfg(test)]
mod tests;
