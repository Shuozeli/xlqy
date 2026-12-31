//! The log a player can copy for a bug report: the last lines of the client,
//! without account, password, login token or server address.

use std::collections::VecDeque;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use godot::prelude::*;

use crate::XlqyBridge;

const LINES: usize = 400;
const HIDDEN: &str = "***";

static LOG: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
/// What must never leave the device, whatever message holds it.
static SECRETS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Hide `value` in every copied log from now on.
pub(crate) fn hide(value: &str) {
    let value = value.trim();
    let mut secrets = SECRETS.lock().unwrap();
    if !value.is_empty() && !secrets.iter().any(|known| known == value) {
        secrets.push(value.to_owned());
        // A password that contains another secret is hidden as a whole.
        secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    }
}

/// Hide a server address and its host name.
pub(crate) fn hide_address(url: &str) {
    hide(url);
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?']).next().unwrap_or(rest);
    hide(authority);
    if let Some((host, _port)) = authority.rsplit_once(':') {
        hide(host);
    }
}

/// One line for the system console and the copied log.
pub(crate) fn record(line: &str) {
    eprintln!("[xlqy-godot] {line}");
    push(&mut LOG.lock().unwrap(), clock(now_seconds()), line);
}

/// `text` as it may leave the device.
pub(crate) fn without_secrets(text: &str) -> String {
    redact(text, &SECRETS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

fn push(log: &mut VecDeque<String>, time: String, line: &str) {
    while log.len() >= LINES {
        log.pop_front();
    }
    log.push_back(format!("{time} {line}"));
}

fn now_seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |age| age.as_secs())
}

/// China Standard Time, as the game's other clocks.
fn clock(unix_seconds: u64) -> String {
    let seconds = (unix_seconds + 8 * 3_600) % 86_400;
    format!("{:02}:{:02}:{:02}", seconds / 3_600, seconds / 60 % 60, seconds % 60)
}

/// `text` without the known secrets, web addresses and IP addresses.
fn redact(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_owned();
    for secret in secrets {
        out = out.replace(secret.as_str(), HIDDEN);
    }
    out.split('\n').map(hide_addresses).collect::<Vec<_>>().join("\n")
}

fn hide_addresses(line: &str) -> String {
    line.split(' ').map(|word| if has_address(word) { HIDDEN } else { word }).collect::<Vec<_>>().join(" ")
}

fn has_address(word: &str) -> bool {
    if ["ws://", "wss://", "http://", "https://"].iter().any(|scheme| word.contains(scheme)) {
        return true;
    }
    word.split(|c: char| !(c.is_ascii_hexdigit() || matches!(c, '.' | ':' | '[' | ']'))).any(|part| {
        let part = part.trim_matches([':', '.']);
        // `::` alone is Rust's path separator, not an address.
        part.len() > 4
            && (part.parse::<IpAddr>().is_ok() || part.parse::<SocketAddr>().is_ok())
            && part.contains(|c: char| c.is_ascii_digit())
    })
}

#[godot_api(secondary)]
impl XlqyBridge {
    /// The copied text: `head` (version, device), the client's own lines and
    /// `engine`, the lines Godot printed.
    #[func]
    pub fn log_report(&self, head: GString, engine: PackedStringArray) -> GString {
        let mut lines = vec![head.to_string(), format!("版本 {}", crate::version_gate::current_release())];
        lines.push("—— 连接 ——".into());
        lines.extend(LOG.lock().unwrap().iter().cloned());
        lines.push("—— 程序 ——".into());
        lines.extend(engine.as_slice().iter().map(ToString::to_string));
        GString::from(&redact(&lines.join("\n"), &SECRETS.lock().unwrap()))
    }
}

/// Error reports (`error_report`), fed by `ClientLog.gd`.
#[godot_api(secondary)]
impl XlqyBridge {
    /// An error Godot printed: its words, and `file:line function`.
    #[func]
    fn note_engine_error(&self, words: GString, place: GString, script: bool) {
        let (words, place) = (words.to_string(), place.to_string());
        if script {
            crate::e2e_rpc::note_script_error(&format!("{words} ({place})"));
        }
        crate::error_report::engine_error(&words, &place, script);
    }

    /// A line of our own scripts about loading: `[boot] …`.
    #[func]
    fn note_loading(&self, words: GString) {
        crate::error_report::note(crate::error_report::Topic::Loading, &words.to_string());
    }

    /// Whether Android should be asked why the last run ended.
    #[func]
    fn last_run_was_cut(&self) -> bool {
        crate::error_report::run_was_cut()
    }

    /// Android's answer; `reason` 0: it does not know.
    #[func]
    fn note_last_end(&self, reason: i32, ended_at: i64, memory_kb: i64) {
        crate::error_report::cut_run(reason, ended_at, memory_kb);
    }
}

#[cfg(test)]
#[path = "client_log_tests.rs"]
mod tests;
