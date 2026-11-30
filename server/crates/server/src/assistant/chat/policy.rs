use xlqy3_shared::assistant_chat::Config;

/// Form-lifetime ChatTime/m_ChatLine: never reset by Run, Stop or config edits.
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    callbacks: u64,
    line: usize,
}

pub(crate) fn valid_config(config: &Config) -> bool {
    config.channel <= xlqy3_shared::chat_channel::GUILD
        && config
            .lines
            .iter()
            .all(|line| !line.contains(['\0', '\r', '\n']) && !encoding_rs::GBK.encode(line).2)
}

impl State {
    /// Called once per admitted MainLoop callback, even idle/dead, before medicine.
    /// Delayed callbacks are not elapsed-time catchup and never emit a burst.
    pub(crate) fn advance(&mut self, config: &Config) -> Option<(u8, String)> {
        if !config.enabled {
            return None;
        }
        let previous = self.callbacks;
        self.callbacks = self.callbacks.saturating_add(1);
        if previous < u64::from(config.interval_seconds.max(10)) {
            return None;
        }
        self.callbacks = 0;
        if config.lines.is_empty() {
            return None;
        }
        // Source can retain an out-of-range cursor after editing the Memo;
        // that callback consumes a blank line before wrapping, not a modulo jump.
        let text = config
            .lines
            .get(self.line)
            .map(String::as_str)
            .unwrap_or("");
        self.line = self.line.saturating_add(1);
        if self.line >= config.lines.len() {
            self.line = 0;
        }
        if config.channel > xlqy3_shared::chat_channel::GUILD {
            return None;
        }
        let (encoded, _, malformed) = encoding_rs::GBK.encode(text);
        if malformed || encoded.len() < 2 {
            return None;
        }
        // TmNetChat.Text[80], reserve the terminator. Do not emit half a GBK glyph.
        // This deliberately avoids the original byte-cut corruption at byte79.
        let mut end = encoded.len().min(79);
        loop {
            let (decoded, _, errors) = encoding_rs::GBK.decode(&encoded[..end]);
            if !errors {
                return Some((config.channel, decoded.into_owned()));
            }
            end -= 1;
        }
    }
}
