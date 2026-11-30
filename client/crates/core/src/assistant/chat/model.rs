/// Typed projection of the saved source chat settings, not a timer or transport.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub channel: u8,
    pub interval_seconds: u32,
    pub lines: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            channel: crate::chat_channel::WORLD,
            interval_seconds: 60,
            lines: vec![],
        }
    }
}
