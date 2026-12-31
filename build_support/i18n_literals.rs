//! Bare Chinese string literals in production Rust (i18n design §2, rule 4).
//!
//! A literal containing CJK is either wrapped in a translation call
//! (`tr!`, `tr`, `tr_ui`, `tr_format`, `localize_template`) or it is an
//! approved identity key / not-yet-wrapped display string listed in
//! `data/i18n/literal_allowlist/<area>.tsv`. The ratchet tests of the server
//! and the client compare the current census with that list: a new bare
//! literal fails, and so does a listed one that disappeared (regenerate with
//! `XLQY_I18N_BLESS=1` so the list only ever shrinks in review).
//!
//! Test-only code is skipped: `tests/` directories, `tests.rs` and
//! `*_tests.rs` files, `*_tests` folders, and items behind `#[cfg(test)]` / `#[cfg(all(test, ..))]`.
//! Comments are skipped; raw strings are handled; byte strings are ignored.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Calls whose first string literal is a translation key, not a bare literal.
const WRAPPERS: &[&str] = &["tr!", "tr", "tr_ui", "tr_format", "localize_template"];

/// (relative file, raw literal text without quotes) -> occurrences.
pub type Census = BTreeMap<(String, String), usize>;

pub fn contains_cjk(text: &str) -> bool {
    text.chars()
        .any(|c| ('\u{3400}'..='\u{9fff}').contains(&c) || ('\u{f900}'..='\u{faff}').contains(&c))
}

pub fn is_test_path(relative: &Path) -> bool {
    let folder = |name: &str| name == "tests" || name.ends_with("_tests");
    relative
        .components()
        .any(|part| part.as_os_str().to_str().is_some_and(folder))
        || relative
            .file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|stem| stem == "tests" || stem.ends_with("_tests"))
}

/// Bare CJK literals of one production source file, in order.
pub fn bare_literals(source: &str) -> Vec<String> {
    if source.contains("#![cfg(test)]") {
        return Vec::new();
    }
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    // Brace depth at which a `#[cfg(test)]` item started, while skipping it.
    let mut depth = 0usize;
    let mut skip_from: Option<usize> = None;
    let mut pending_test_attr = false;
    while i < bytes.len() {
        let b = bytes[i];
        // Comments.
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i = source[i..].find('\n').map_or(bytes.len(), |n| i + n);
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            let mut nest = 1;
            i += 2;
            while i < bytes.len() && nest > 0 {
                if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    nest += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    nest -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        // Attributes: notice `#[cfg(test)]` and `#[cfg(all(test, ...))]`.
        if b == b'#' && bytes.get(i + 1) == Some(&b'[') {
            let end = source[i..].find(']').map_or(bytes.len(), |n| i + n + 1);
            let attr: String = source[i..end].chars().filter(|c| !c.is_whitespace()).collect();
            if attr.starts_with("#[cfg(test)") || attr.starts_with("#[cfg(all(test") {
                pending_test_attr = true;
            }
            i = end;
            continue;
        }
        // Strings.
        if let Some((start, body_start, body_end, end)) = string_at(source, i) {
            let in_test = skip_from.is_some();
            let is_byte_string = start > 0 && bytes[start - 1] == b'b' && is_token_start(bytes, start - 1);
            if !in_test && !is_byte_string {
                let body = &source[body_start..body_end];
                if contains_cjk(body) && !wrapped(source, start) {
                    out.push(body.to_owned());
                }
            }
            i = end;
            continue;
        }
        // Char literals and lifetimes.
        if b == b'\'' {
            i = skip_char_or_lifetime(bytes, i);
            continue;
        }
        match b {
            b'{' => {
                if pending_test_attr && skip_from.is_none() {
                    skip_from = Some(depth);
                    pending_test_attr = false;
                }
                depth += 1;
            }
            b'}' => {
                depth = depth.saturating_sub(1);
                if skip_from == Some(depth) {
                    skip_from = None;
                }
            }
            b';' if pending_test_attr && skip_from.is_none() => {
                // `#[cfg(test)] mod name;` or a test-only `use`.
                pending_test_attr = false;
            }
            _ => {}
        }
        i += char_len(b);
    }
    out
}

fn char_len(lead: u8) -> usize {
    match lead {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

fn is_token_start(bytes: &[u8], at: usize) -> bool {
    at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_')
}

/// `"..."` or `r#"..."#` starting at `i` (the `r` or the quote):
/// (quote start, body start, body end, end).
fn string_at(source: &str, i: usize) -> Option<(usize, usize, usize, usize)> {
    let bytes = source.as_bytes();
    if bytes[i] == b'"' {
        let mut j = i + 1;
        while j < bytes.len() {
            match bytes[j] {
                b'\\' => j += 2,
                b'"' => return Some((i, i + 1, j, j + 1)),
                _ => j += 1,
            }
        }
        return Some((i, i + 1, bytes.len(), bytes.len()));
    }
    if bytes[i] == b'r' && is_token_start(bytes, i) || (bytes[i] == b'r' && i > 0 && bytes[i - 1] == b'b') {
        let mut j = i + 1;
        let mut hashes = 0;
        while bytes.get(j) == Some(&b'#') {
            hashes += 1;
            j += 1;
        }
        if bytes.get(j) != Some(&b'"') {
            return None;
        }
        let close = format!("\"{}", "#".repeat(hashes));
        let body_start = j + 1;
        let body_end = source[body_start..]
            .find(&close)
            .map_or(bytes.len(), |n| body_start + n);
        let end = (body_end + close.len()).min(bytes.len());
        return Some((i, body_start, body_end, end));
    }
    None
}

fn skip_char_or_lifetime(bytes: &[u8], i: usize) -> usize {
    // '\x', '\u{..}', 'c' (multi-byte too); otherwise a lifetime.
    if bytes.get(i + 1) == Some(&b'\\') {
        let mut j = i + 2;
        while j < bytes.len() && bytes[j] != b'\'' {
            j += 1;
        }
        return j + 1;
    }
    if let Some(&lead) = bytes.get(i + 1) {
        let len = char_len(lead);
        if bytes.get(i + 1 + len) == Some(&b'\'') {
            return i + 2 + len;
        }
    }
    i + 1
}

/// True when the literal at `start` is the key argument of a wrapper call.
fn wrapped(source: &str, start: usize) -> bool {
    // `tr!(in locale; "..."`: the key follows the locale clause.
    let before = source[..start].trim_end();
    if let Some(clause) = before.strip_suffix(';') {
        if let Some(at) = clause.rfind("tr!(") {
            let inner = clause[at + 4..].trim_start();
            if inner.starts_with("in ") && !inner.contains(';') {
                return true;
            }
        }
    }
    // Walk back to the innermost unclosed `(` within this expression.
    let bytes = source.as_bytes();
    let mut j = start;
    let mut close = 0usize;
    let floor = start.saturating_sub(240);
    while j > floor {
        j -= 1;
        match bytes[j] {
            b')' => close += 1,
            b'(' if close == 0 => {
                let head = source[..j].trim_end();
                return WRAPPERS.iter().any(|name| {
                    head.ends_with(name)
                        && head[..head.len() - name.len()]
                            .chars()
                            .last()
                            .map_or(true, |c| !(c.is_alphanumeric() || c == '_'))
                });
            }
            b'(' => close -= 1,
            b';' | b'{' | b'}' => return false,
            _ => {}
        }
    }
    false
}

/// Every production `.rs` file under `roots` (relative to `base`).
pub fn census(base: &Path, roots: &[&str]) -> Census {
    let mut files = Vec::new();
    for root in roots {
        collect(&base.join(root), &mut files);
    }
    files.sort();
    let mut out = Census::new();
    for path in files {
        let relative = path.strip_prefix(base).unwrap_or(&path).to_path_buf();
        if is_test_path(&relative) {
            continue;
        }
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        let key = relative.to_string_lossy().replace('\\', "/");
        for literal in bare_literals(&source) {
            *out.entry((key.clone(), literal)).or_default() += 1;
        }
    }
    out
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            collect(&path, files);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            files.push(path);
        }
    }
}

/// `file \t count \t literal` lines, sorted.
pub fn render_allowlist(census: &Census) -> String {
    let mut out = String::from(
        "# Approved bare Chinese literals (identity keys and not-yet-wrapped text).\n\
         # Generated by the i18n literal ratchet (XLQY_I18N_BLESS=1); it may only shrink.\n",
    );
    for ((file, literal), count) in census {
        out.push_str(&format!("{file}\t{count}\t{}\n", escape(literal)));
    }
    out
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

pub fn parse_allowlist(text: &str) -> Census {
    let mut out = Census::new();
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let mut parts = line.splitn(3, '\t');
        let (Some(file), Some(count), Some(literal)) = (parts.next(), parts.next(), parts.next()) else {
            panic!("malformed allowlist line {line:?}");
        };
        let count: usize = count.parse().expect("allowlist count");
        let literal = unescape(literal);
        out.insert((file.to_owned(), literal), count);
    }
    out
}

/// Differences between the census and the allowlist: (new or grown, stale).
pub fn compare(current: &Census, allowed: &Census) -> (Vec<String>, Vec<String>) {
    let mut grown = Vec::new();
    let mut stale = Vec::new();
    for (key, count) in current {
        let limit = allowed.get(key).copied().unwrap_or(0);
        if *count > limit {
            grown.push(format!("{} x{} (allowed {limit}): {:?}", key.0, count, key.1));
        }
    }
    for (key, limit) in allowed {
        let count = current.get(key).copied().unwrap_or(0);
        if count < *limit {
            stale.push(format!("{} x{count} (listed {limit}): {:?}", key.0, key.1));
        }
    }
    (grown, stale)
}

/// The ratchet: compare `census(base, roots)` with `allowlist`; with
/// `XLQY_I18N_BLESS=1` rewrite the list instead.
pub fn check(base: &Path, roots: &[&str], allowlist: &Path) {
    let current = census(base, roots);
    if std::env::var_os("XLQY_I18N_BLESS").is_some() {
        fs::create_dir_all(allowlist.parent().unwrap()).unwrap();
        fs::write(allowlist, render_allowlist(&current)).unwrap();
        return;
    }
    let text = fs::read_to_string(allowlist)
        .unwrap_or_else(|e| panic!("read {}: {e}", allowlist.display()));
    let (grown, stale) = compare(&current, &parse_allowlist(&text));
    assert!(
        grown.is_empty(),
        "new bare Chinese literals: wrap display text with tr!/tr (keys stay bare only with review):\n{}",
        grown.join("\n")
    );
    assert!(
        stale.is_empty(),
        "allowlist entries no longer present; shrink {} (XLQY_I18N_BLESS=1):\n{}",
        allowlist.display(),
        stale.join("\n")
    );
}
